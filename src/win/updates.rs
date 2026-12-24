use super::*;
use hecloop::{
    semver::Version,
    update::*,
    update_policy::{Permission, Schedule, permission},
};
use install::Ready;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{SystemTime, UNIX_EPOCH},
};

pub const TIMER: usize = 12;
fn schedule_timer(delay: u64, set: impl FnOnce(u32) -> usize) -> bool {
    set(delay.saturating_mul(1000).clamp(1, i32::MAX as u64) as u32) != 0
}
#[test]
fn timer_failure_and_recovery() {
    assert!(!schedule_timer(0, |ms| {
        assert_eq!(ms, 1);
        0
    }));
    assert!(schedule_timer(1800, |ms| {
        assert_eq!(ms, 1_800_000);
        12
    }));
    assert!(schedule_timer(u64::MAX, |ms| {
        assert_eq!(ms, i32::MAX as u32);
        12
    }));
}
pub(super) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn background_priority() {
    unsafe {
        if SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) == 0 {
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Idle,
    Checking,
    Current,
    Offer(Version),
    Loading(u8),
    Verifying,
    Pending,
    Confirm,
    Preparing,
    Installing,
    Installed,
    Failed(Error),
}
use State::*;
enum Message {
    State(State),
    Checked(Option<String>, Option<Version>),
    Done(Result<Outcome>),
}
enum Outcome {
    Cached(Ready),
    NotStaged,
    Current,
    Offer(Version),
    Existing(Ready),
    Downloaded(Version, install::Staged),
    Handoff,
}
struct Job {
    _wake: files::Wake,
    cancel: Arc<AtomicBool>,
    rx: mpsc::Receiver<Message>,
    auto: bool,
    // A named kernel object serializes work across optional multiple instances.
    _lock: Handle,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

fn resolve(
    response: http::Response,
    cache: &Schedule,
) -> Result<(Option<String>, Option<Version>)> {
    match response {
        http::Response::Unchanged if cache.etag.is_some() => Ok((cache.etag.clone(), cache.offer)),
        http::Response::Unchanged => Err(Error::Invalid),
        http::Response::Body(body, tag) => Ok((tag, latest(&body)?)),
    }
}
fn fetch(
    auto: bool,
    requested: Option<Version>,
    cache: &Schedule,
    cancel: &AtomicBool,
    notify: impl Fn(Message),
) -> Result<Outcome> {
    let check = |_: usize| {
        if cancel.load(Ordering::Acquire) {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    };
    check(0)?;
    let response = http::request(LATEST, MAX_API, cache.etag.as_deref(), check)?;
    let unchanged = matches!(response, http::Response::Unchanged);
    let (tag, offer) = resolve(response, cache)?;
    check(0)?;
    notify(Message::Checked(tag, offer));
    let staged = install::staged()?;
    if let Some(old) = staged
        && Some(old.version) != offer
    {
        // A stale package must not become eligible again after restart.
        install::discard(old.auto);
    }
    let Some(v) = offer else {
        return Ok(Outcome::Current);
    };
    if !install::original_name() || requested.is_some_and(|r| r != v) {
        return Ok(Outcome::Offer(v));
    }
    let existing = staged.filter(|old| old.version == v);
    if unchanged && let Some(file) = existing {
        return Ok(Outcome::Existing(file));
    }
    if !auto && requested.is_none() && existing.is_none() {
        return Ok(Outcome::Offer(v));
    }
    notify(Message::State(Loading(0)));
    let raw = http::get(&url(v, MANIFEST), MAX_JSON, check)?;
    let sig = http::get(&url(v, SIGNATURE), 64, check)?;
    let verified = Manifest::verify(&raw, &sig, Some(v))?;
    if let Some(file) = existing {
        if file.matches(&raw)? {
            return Ok(Outcome::Existing(file));
        }
        install::discard(file.auto);
        if !auto && requested.is_none() {
            return Ok(Outcome::Offer(v));
        }
    }
    let mut progress = 0;
    let bytes = http::get(&url(v, EXE), verified.size, |n| {
        check(n)?;
        let pct = (n * 100 / verified.size) as u8;
        if pct >= progress + 5 || pct == 100 && progress != 100 {
            progress = pct;
            notify(Message::State(Loading(pct)));
        }
        Ok(())
    })?;
    check(0)?;
    notify(Message::State(Verifying));
    verified.check_exe(&bytes)?;
    check(0)?;
    Ok(Outcome::Downloaded(
        verified.version,
        install::Staged::write(&raw, &sig, &bytes)?,
    ))
}

pub struct Updates {
    pub state: State,
    pub auto: bool,
    pub timer_failed: bool,
    pub ready: Option<Ready>,
    job: Option<Job>,
    watch: Option<guard::Watch>,
    manual: bool,
    schedule: Schedule,
    deferred: Option<Version>,
    startup: bool,
    original: bool,
}
impl Updates {
    pub fn new() -> Self {
        Self::initial(registry::auto_updates(), install::original_name())
    }
    fn initial(auto: bool, original: bool) -> Self {
        Self {
            state: Idle,
            timer_failed: false,
            auto,
            ready: None,
            job: None,
            watch: None,
            manual: false,
            schedule: Schedule::default(),
            deferred: None,
            startup: false,
            original,
        }
    }
    fn defer(&mut self) {
        self.deferred = self.ready.map(|f| f.version);
        self.reset_install();
        self.state = Pending;
    }
    pub fn locked(&self) -> bool {
        matches!(self.state, Preparing | Installing)
    }
    pub fn label(&self, en: bool) -> String {
        let l = |r, e| if en { e } else { r };
        if self.cancelling() {
            return l("Отмена…", "Cancelling…").into();
        }
        match self.state {
            Offer(_) if !self.original => l("Проверить обновления", "Check for updates").into(),
            Offer(v) => format!("{} {v}", l("Скачать", "Download")),
            Checking => l("Проверяем…", "Checking…").into(),
            Loading(n) => format!("{} {n}%", l("Загрузка", "Downloading")),
            Verifying => l("Проверяем файл…", "Verifying file…").into(),
            Preparing | Installing => l("Установка…", "Installing…").into(),
            Confirm => l("Остановить и установить", "Stop and install").into(),
            _ if self.manual || self.watch.is_some() => {
                l("Отменить ожидание", "Cancel pending install").into()
            }
            _ if self.ready.is_some() => {
                l("Установить и перезапустить", "Install and restart").into()
            }
            Failed(_) => l("Повторить проверку", "Try again").into(),
            _ => l("Проверить обновления", "Check for updates").into(),
        }
    }
    fn cancelling(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|job| job.cancel.load(Ordering::Acquire))
    }
    pub fn note(&self, en: bool, running: bool) -> String {
        if self.cancelling() {
            return String::new();
        }
        let l = |r, e| if en { e } else { r };
        if !self.original && matches!(self.state, Idle | Current | Offer(_)) {
            return l("Для автоматической установки требуется исходное имя HecLoop.exe. Переименуйте приложение или обновите его вручную.","Automatic installation requires the original filename HecLoop.exe. Rename the application or update manually.").into();
        }
        let s = match self.state {
            Idle => ("", ""),
            Checking => (
                "Проверяем стабильные выпуски на GitHub.",
                "Checking stable releases on GitHub.",
            ),
            Current => (
                "Установлена последняя версия",
                "You have the latest version",
            ),
            Loading(_) => (
                "Скачиваем в фоне. Кликер продолжит работу.",
                "Downloading in the background. Clicking can continue.",
            ),
            Verifying => (
                "Проверяем подлинность и целостность файла.",
                "Verifying authenticity and integrity.",
            ),
            Offer(_) => (
                "Доступна новая стабильная версия.",
                "A new stable version is available.",
            ),
            Pending => {
                let Some(file) = self.ready else {
                    return String::new();
                };
                let why = match self.watch.as_ref().map(|w| w.phase) {
                    _ if self.deferred == Some(file.version) => l(
                        "Установка отложена до перезапуска или вашей команды.",
                        "Deferred until restart or manual installation.",
                    ),
                    _ if running => l(
                        "Кликер активен. Автоматическая установка отложена.",
                        "Automation is armed. Installation is deferred.",
                    ),
                    Some(guard::Phase::Target) => l(
                        "Ожидаем завершения всех целевых процессов.",
                        "Waiting for all target processes to exit.",
                    ),
                    Some(guard::Phase::Quiet) => l(
                        "Ожидаем 30 секунд без целевых процессов.",
                        "Waiting for 30 seconds without a target process.",
                    ),
                    Some(guard::Phase::Denied) => l(
                        "Доступ к процессу ограничен. Повторим проверку.",
                        "Limited process access. Retrying automatically.",
                    ),
                    Some(guard::Phase::Exited) => l(
                        "Процесс завершился во время проверки. Проверим снова.",
                        "Process exited during the check. Retrying.",
                    ),
                    Some(guard::Phase::Snapshot) => l(
                        "Список процессов недоступен. Повторим проверку.",
                        "Process list unavailable. Retrying.",
                    ),
                    Some(guard::Phase::Unknown) => l(
                        "Не удалось проверить процесс. Повторим проверку.",
                        "Cannot confirm process status. Retrying.",
                    ),
                    Some(guard::Phase::Clear) => l(
                        "Закончите редактирование для установки.",
                        "Finish editing to allow installation.",
                    ),
                    None if self.auto && file.auto => l(
                        "Установка при следующем запуске или по кнопке выше.",
                        "Install on next launch or use the button above.",
                    ),
                    None => l(
                        "Установите обновление, когда будет удобно.",
                        "Install when convenient.",
                    ),
                };
                return format!("{} {}. {why}", l("Готово", "Ready"), file.version);
            }
            Confirm => (
                "Остановить кликер и отпустить клавиши? Подтвердите кнопкой выше или нажмите Esc.",
                "Stop clicking and release held keys? Confirm above or press Esc.",
            ),
            Preparing => (
                "Ожидаем отпускания клавиш…",
                "Waiting for held keys to be released…",
            ),
            Installing => (
                "Повторно проверяем файл и условия установки.",
                "Rechecking the file and installation conditions.",
            ),
            Installed => ("Обновление установлено.", "Update installed."),
            Failed(e) => match e {
                Error::Offline => (
                    "Нет соединения с GitHub. Проверьте сеть и повторите попытку.",
                    "Could not reach GitHub. Check your connection and retry.",
                ),
                Error::Source => (
                    "Источник обновлений недоступен (404). Повторите попытку позже.",
                    "Update source unavailable (404). Try again later.",
                ),
                Error::Rate | Error::RetryAfter(_) => (
                    "GitHub ограничил число запросов. Повторите попытку позже.",
                    "GitHub limited requests. Please try again later.",
                ),
                Error::Untrusted => (
                    "В сборке нет доверенного ключа. Установка заблокирована.",
                    "No trusted key in this build. Installation is blocked.",
                ),
                Error::Invalid => (
                    "Некорректные данные выпуска. Файл не установлен.",
                    "Invalid release data. No changes were made.",
                ),
                Error::Signature | Error::Integrity => (
                    "Подпись или файл не прошли проверку. Установка отменена.",
                    "Signature or file verification failed. Installation cancelled.",
                ),
                Error::Storage => (
                    "Не удалось сохранить обновление. Проверьте доступ к папке и свободное место.",
                    "Cannot save the update. Check folder access and available disk space.",
                ),
                Error::Busy => (
                    "Закройте другие экземпляры программы и повторите попытку.",
                    "Close other instances of HecLoop and try again.",
                ),
                Error::Rollback => (
                    "Сбой обновления. Запущена прежняя версия.",
                    "The update failed. The previous version is running.",
                ),
                Error::Cancelled => ("Обновление отменено.", "Update cancelled."),
            },
        };
        if en { s.1.into() } else { s.0.into() }
    }
    fn spawn(
        &mut self,
        h: HWND,
        auto: bool,
        task: impl FnOnce(&AtomicBool, &dyn Fn(Message)) -> Result<Outcome> + Send + 'static,
    ) -> Result<()> {
        if self.job.is_some() {
            return Err(Error::Busy);
        }
        let lock = unsafe {
            let lock = Handle::new(CreateMutexW(
                null(),
                0,
                wide(r"Local\HecLoop.Fetch").as_ptr(),
            ))
            .ok_or(Error::Busy)?;
            if GetLastError() == ERROR_ALREADY_EXISTS {
                return Err(Error::Busy);
            }
            lock
        };
        let wake = files::Wake::new(h, files::UPDATE_JOB).ok_or(Error::Busy)?;
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let token = cancel.clone();
        let addr = h as usize;
        std::thread::Builder::new()
            .name("Stable update".into())
            .spawn(move || {
                background_priority();
                let notify = |msg| {
                    if tx.send(msg).is_ok() {
                        unsafe {
                            let _ = PostMessageW(addr as HWND, UPDATE, 0, 0);
                        }
                    }
                };
                let outcome = task(&token, &notify);
                notify(Message::Done(outcome));
            })
            .map_err(|_| Error::Busy)?;
        self.job = Some(Job {
            _wake: wake,
            auto,
            cancel,
            rx,
            _lock: lock,
        });
        Ok(())
    }
    pub fn cancel_confirmation(&mut self) {
        if self.state == Confirm {
            self.state = Pending;
        }
    }
    fn reset_install(&mut self) {
        self.watch = None;
        self.manual = false;
        self.cancel_confirmation();
    }
}
impl App {
    fn update_ui(&mut self) {
        if let Some(p) = &mut self.info {
            p.recheck = self.updates.ready.is_some();
            self.help_damage();
        }
    }
    fn arm_timer(&mut self) {
        self.updates.timer_failed = false;
        unsafe {
            KillTimer(self.h, TIMER);
            if self.suspended || self.updates.job.is_some() || self.updates.locked() {
                return;
            }
            if let Some(delay) = self.updates.schedule.delay(self.updates.auto, now()) {
                self.updates.timer_failed =
                    !schedule_timer(delay, |ms| SetTimer(self.h, TIMER, ms, None));
                if self.updates.timer_failed {
                    self.update_ui();
                }
            }
        }
    }
    fn record_schedule(&mut self) {
        if self.store.save_schedule(&self.updates.schedule).is_err() {
            self.updates.state = Failed(Error::Storage);
        }
    }
    pub fn scheduled_check(&mut self) {
        unsafe {
            KillTimer(self.h, TIMER);
        }
        if self.suspended
            || !self.updates.auto
            || self.updates.locked()
            || self.updates.job.is_some()
        {
            return;
        }
        if !registry::auto_updates() {
            self.updates.auto = false;
            self.updates.reset_install();
            self.update_ui();
            return;
        }
        let persisted = self.store.schedule();
        if persisted.success > self.updates.schedule.success {
            self.updates.schedule = persisted
        }
        if self.updates.schedule.rebase(now()) {
            self.record_schedule();
        }
        if self.updates.schedule.delay(true, now()) == Some(0) {
            self.start_check(true, None);
        } else {
            self.arm_timer()
        }
    }
    pub fn pause_updates(&mut self) {
        unsafe {
            KillTimer(self.h, TIMER);
        }
        self.updates.watch = None;
        if let Some(j) = &self.updates.job
            && !self.updates.locked()
        {
            j.cancel.store(true, Ordering::Release);
        }
        self.updates.cancel_confirmation();
    }
    pub fn resume_updates(&mut self) {
        self.scheduled_check();
        self.consider_install();
    }
    pub fn update_boot(&mut self, boot: install::Boot, first: bool) {
        self.updates.schedule = self.store.schedule();
        if self.updates.schedule.rebase(now()) {
            self.record_schedule();
        }
        match boot {
            install::Boot::Normal => {
                self.initial_check(first);
                return;
            }
            install::Boot::New(..) => self.updates.state = Installed,
            install::Boot::Recovered(..) => self.updates.state = Failed(Error::Rollback),
        }
        // A helper restart must never immediately re-enter installation.
        self.updates.schedule.success = now();
        self.arm_timer();
    }
    fn initial_check(&mut self, startup: bool) {
        if self.updates.schedule.delay(self.updates.auto, now()) == Some(0)
            && self.updates.job.is_none()
            && !self.suspended
        {
            self.start_check(true, None);
            self.updates.startup = startup && self.updates.job.is_some();
        } else if startup
            && self.updates.auto
            && !self.suspended
            && self.updates.original
            && self.updates.job.is_none()
            && self.updates.schedule.offer.is_some()
            && self.updates.schedule.cooldown(now()) == 0
        {
            // Revalidate an already downloaded package locally. A recent check
            // must neither repeat the network request nor lose next-launch install.
            let cached = self.updates.schedule.offer;
            if self
                .updates
                .spawn(self.h, true, move |_, _| match install::staged()? {
                    Some(file) if Some(file.version) == cached => Ok(Outcome::Cached(file)),
                    _ => Ok(Outcome::NotStaged),
                })
                .is_ok()
            {
                self.updates.startup = true;
                self.updates.state = Verifying;
            } else {
                self.arm_timer();
            }
        } else {
            self.arm_timer();
        }
    }
    pub fn change_auto(&mut self) {
        if self.updates.locked() {
            return;
        }
        let on = !self.updates.auto;
        if self.store.set_updates(on).is_err() {
            self.updates.state = Failed(Error::Storage);
            return;
        }
        self.updates.auto = on;
        self.updates.reset_install();
        if !on {
            if let Some(j) = self.updates.job.as_ref().filter(|j| j.auto) {
                j.cancel.store(true, Ordering::Release);
            }
            self.arm_timer();
        } else {
            self.initial_check(false);
        }
        self.update_ui()
    }
    fn start_check(&mut self, auto: bool, requested: Option<Version>) {
        if self.updates.job.is_some() || self.updates.locked() || self.suspended {
            return;
        }
        unsafe {
            KillTimer(self.h, TIMER);
        }
        self.updates.timer_failed = false;
        let cooldown = self.updates.schedule.cooldown(now());
        if cooldown > 0 {
            self.updates.state = Failed(Error::RetryAfter(cooldown));
            self.arm_timer();
            self.update_ui();
            return;
        }
        let cache = self.updates.schedule.clone();
        let result = self.updates.spawn(self.h, auto, move |token, notify| {
            if auto && !registry::auto_updates() {
                return Err(Error::Cancelled);
            }
            fetch(auto, requested, &cache, token, notify)
        });
        if let Err(e) = result {
            self.updates.schedule.failed(now());
            self.record_schedule();
            self.updates.state = Failed(e);
            self.arm_timer();
        } else {
            self.updates.state = if requested.is_some() {
                Loading(0)
            } else {
                Checking
            };
        }
        self.update_ui()
    }
    pub fn recheck(&mut self) {
        self.start_check(false, None)
    }
    pub fn check_or_install(&mut self) {
        if self.updates.job.is_some() || self.updates.locked() || self.suspended {
            return;
        }
        if let Offer(v) = self.updates.state
            && self.updates.original
        {
            self.start_check(false, Some(v));
            return;
        }
        if self.updates.ready.is_none() {
            self.recheck();
            return;
        }
        if self.updates.manual || self.updates.watch.is_some() {
            self.updates.defer();
            self.update_ui();
            return;
        }
        if permission(
            &self.cfg.active().target,
            self.running,
            self.suspended,
            true,
            false,
        ) == Permission::ConfirmStop
        {
            if self.updates.state != Confirm {
                self.updates.state = Confirm;
                self.update_ui();
                return;
            }
            self.worker.send(worker::Command::Stop);
            self.running = false;
            self.state = 0;
            self.sync_tray();
            self.refresh_help();
            self.redraw();
        }
        self.updates.state = Pending;
        self.updates.deferred = None;
        self.updates.manual = true;
        self.consider_install();
        self.update_ui();
    }
    fn set_ready(&mut self, ready: Option<Ready>) {
        if self.updates.ready != ready {
            self.updates.reset_install();
            if ready.is_some_and(|f| Some(f.version) > self.updates.deferred) {
                self.updates.deferred = None;
            }
            self.updates.ready = ready;
            self.damage_control(Control::Info);
        }
    }
    fn finish_fetch(&mut self, auto: bool, outcome: Result<Outcome>) -> State {
        match outcome {
            Ok(Outcome::Current) => {
                self.set_ready(None);
                Current
            }
            Ok(Outcome::Offer(v)) => {
                self.set_ready(None);
                Offer(v)
            }
            Ok(Outcome::NotStaged) => Idle,
            Ok(Outcome::Existing(ready) | Outcome::Cached(ready)) => {
                self.set_ready(Some(ready));
                Pending
            }
            Ok(Outcome::Downloaded(version, stage)) => {
                if let Err(e) = stage.save(auto) {
                    return Failed(e);
                }
                install::discard(!auto);
                self.set_ready(Some(Ready { version, auto }));
                Pending
            }
            Ok(Outcome::Handoff) => unreachable!(),
            Err(Error::Cancelled) => {
                if self.updates.ready.is_some() {
                    Pending
                } else {
                    Idle
                }
            }
            Err(e) => {
                // A failed revalidation must not leave stale installation permission.
                self.set_ready(None);
                Failed(e)
            }
        }
    }
    pub fn update_event(&mut self) {
        if let Some(w) = self.updates.watch.as_mut()
            && w.receive()
        {
            self.consider_install();
            self.update_ui();
        }
        while let Some(job) = self.updates.job.as_ref() {
            let auto = job.auto;
            let message = match job.rx.try_recv() {
                Ok(m) => m,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(_) => Message::Done(Err(Error::Offline)),
            };
            let cancelled = job.cancel.load(Ordering::Acquire);
            match message {
                Message::State(s) if !cancelled => self.updates.state = s,
                Message::Checked(tag, offer) if !cancelled => {
                    // A withdrawn or superseded release must not win a race
                    // with a new download, even if that download fails.
                    if self
                        .updates
                        .ready
                        .is_some_and(|old| Some(old.version) != offer)
                    {
                        self.set_ready(None);
                    }
                    self.updates.schedule.checked(now(), tag, offer);
                    // Commit the validator only after the corresponding manifest is resolved.
                }
                Message::Done(outcome) => {
                    let _lock = self.updates.job.take();
                    if self.updates.state == Installing {
                        if matches!(outcome, Ok(Outcome::Handoff))
                            && !self.running
                            && !self.suspended
                        {
                            unsafe {
                                self.tray.dismiss();
                                self.hot.clear(self.h);
                                self.tray.remove(self.h);
                                DestroyWindow(self.h);
                            }
                            return;
                        }
                        self.updates.reset_install();
                        let e = outcome.err().unwrap_or(Error::Cancelled);
                        if matches!(e, Error::Integrity | Error::Signature | Error::Invalid) {
                            if let Some(file) = self.updates.ready {
                                install::discard(file.auto)
                            }
                            self.set_ready(None);
                        }
                        self.updates.state = Failed(e);
                    } else {
                        let result = if cancelled || auto && !registry::auto_updates() {
                            Err(Error::Cancelled)
                        } else {
                            outcome
                        };
                        let aborted = matches!(result, Err(Error::Cancelled));
                        let local = matches!(result, Ok(Outcome::Cached(_) | Outcome::NotStaged));
                        self.updates.startup &=
                            matches!(result, Ok(Outcome::Existing(_) | Outcome::Cached(_)));
                        let completed = matches!(
                            result,
                            Ok(Outcome::Existing(_) | Outcome::Current | Outcome::Downloaded(..))
                        );
                        if !completed && !local {
                            self.updates.schedule.etag = None;
                        }
                        self.updates.state = self.finish_fetch(auto, result);
                        if !aborted && !local {
                            if let Failed(e) = self.updates.state {
                                self.updates.schedule.etag = None;
                                if let Error::RetryAfter(delay) = e {
                                    self.updates.schedule.fail_for(now(), delay)
                                } else {
                                    self.updates.schedule.failed(now())
                                }
                            } else if completed {
                                self.updates.schedule.success = now();
                                self.updates.schedule.reset_retry()
                            }
                            self.record_schedule();
                        }
                        self.consider_install();
                        if self.updates.state != Preparing {
                            self.updates.startup = false;
                        }
                    }
                    self.arm_timer();
                    break;
                }
                _ => {}
            }
        }
        self.update_ui();
    }
    pub fn reset_install(&mut self) {
        self.updates.reset_install();
        self.consider_install();
    }
    pub fn editing(&self) -> bool {
        self.profile_dialog.is_some()
            || self.popup.is_some()
            || self.interval.is_some()
            || self.tray.open()
            || self.dirty
            || self.file_job.is_some()
            || self.down.is_some()
    }
    pub fn consider_install(&mut self) {
        let Some(file) = self.updates.ready else {
            return;
        };
        let manual = self.updates.manual;
        if !self.updates.original
            || self.updates.deferred == Some(file.version)
            || self.running
            || self.suspended
            || !(manual || file.auto && self.updates.auto)
        {
            self.updates.watch = None;
            return;
        }
        if self.updates.locked() || self.updates.job.is_some() {
            return;
        }
        let target = &self.cfg.active().target;
        match permission(
            target,
            self.running,
            self.suspended,
            manual,
            self.updates.startup,
        ) {
            Permission::Watch => {
                if self
                    .updates
                    .watch
                    .as_ref()
                    .is_none_or(|w| w.binding != *target || w.manual != manual)
                {
                    self.updates.watch = guard::Watch::start(self.h, target.clone(), manual);
                }
                let Some(w) = &self.updates.watch else {
                    self.updates.state = Failed(Error::Busy);
                    return;
                };
                if w.phase != guard::Phase::Clear {
                    return;
                }
            }
            Permission::Direct => {}
            _ => return,
        }
        if self.editing() {
            self.updates.watch = None;
            return;
        }
        if !manual && !registry::auto_updates() {
            self.updates.watch = None;
            return;
        }
        self.updates.state = Preparing;
        unsafe {
            KillTimer(self.h, TIMER);
        }
        // Never send this command while armed, including waiting for focus.
        if !self.worker.try_send(worker::Command::PrepareInstall) {
            self.released(false);
        }
    }
    pub fn released(&mut self, idle: bool) {
        if self.updates.state != Preparing {
            return;
        }
        let target = self.cfg.active().target.clone();
        let Some(file) = self.updates.ready else {
            return;
        };
        let automatic = !self.updates.manual;
        let startup = std::mem::take(&mut self.updates.startup);
        let allowed = match permission(&target, self.running, self.suspended, !automatic, startup) {
            Permission::Watch => self
                .updates
                .watch
                .as_ref()
                .is_some_and(|w| w.phase == guard::Phase::Clear && w.binding == target),
            Permission::Direct => true,
            _ => false,
        };
        self.updates.watch = None;
        let result =
            if !idle || !allowed || self.editing() || automatic && !registry::auto_updates() {
                Err(Error::Cancelled)
            } else {
                self.commit_interval();
                self.remember();
                if !self.flush() {
                    Err(Error::Storage)
                } else {
                    self.updates.spawn(self.h, automatic, move |_, _| {
                        install::launch(file, &target, automatic, automatic && !startup)?;
                        Ok(Outcome::Handoff)
                    })
                }
            };
        match result {
            Ok(()) => self.updates.state = Installing,
            Err(e) => {
                self.updates.state = Failed(e);
                self.updates.reset_install();
                self.arm_timer();
            }
        }
        self.update_ui();
    }
}

#[test]
fn cancellation_and_renamed_binary() {
    let v = version("10.0.0").unwrap();
    let mut u = Updates::initial(true, true);
    u.ready = Some(Ready {
        version: v,
        auto: true,
    });
    u.manual = true;
    u.defer();
    u.reset_install();
    assert!(u.auto && !u.manual && u.ready.is_some());
    assert_eq!(u.deferred, Some(v));
    assert!(u.note(true, false).contains("Deferred"));
    assert!(Updates::initial(true, true).deferred.is_none());
    let mut u = Updates::initial(true, false);
    u.state = Offer(v);
    for en in [true, false] {
        assert!(u.note(en, false).contains(EXE));
    }
    assert_eq!(u.label(true), "Check for updates");
}

#[test]
fn validation_reuses_only_a_tagged_response_and_withdrawal_clears_the_offer() {
    let mut cache = Schedule::default();
    assert!(resolve(http::Response::Unchanged, &cache).is_err());
    let v = version("10.0.0").unwrap();
    cache.checked(100, Some("\"valid\"".into()), Some(v));
    assert_eq!(
        resolve(http::Response::Unchanged, &cache),
        Ok((cache.etag.clone(), Some(v)))
    );
    let retired =
        br#"{"draft":false,"prerelease":false,"published_at":"2026","tag_name":"v3.2.3"}"#;
    assert_eq!(
        resolve(http::Response::Body(retired.to_vec(), None), &cache),
        Ok((None, None))
    );
    let cancelled = AtomicBool::new(true);
    assert!(matches!(
        fetch(true, None, &cache, &cancelled, |_| panic!()),
        Err(Error::Cancelled)
    ));
}
