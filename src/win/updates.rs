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
    Current,
    Offer(Version),
    Existing(Ready),
    Downloaded(Version, install::Staged),
    Handoff,
}
struct Job {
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
    let v = if let Some(v) = requested {
        v
    } else {
        let (tag, offer) = match http::request(LATEST, MAX_API, cache.etag.as_deref(), check)? {
            http::Response::Unchanged => (cache.etag.clone(), cache.offer),
            http::Response::Body(body, tag) => (tag, latest(&body)?),
        };
        check(0)?;
        if let Some(previous) = cache.offer
            && Some(previous) != offer
            && let Some(old) = install::staged()?
            && old.version == previous
        {
            install::discard(old.auto);
        }
        notify(Message::Checked(tag, offer));
        let Some(v) = offer else {
            return Ok(Outcome::Current);
        };
        v
    };
    if let Some(ready) = install::staged()? {
        if ready.version == v {
            return Ok(Outcome::Existing(ready));
        }
        if ready.version > v {
            return Err(Error::Invalid);
        }
    }
    if !auto && requested.is_none() {
        return Ok(Outcome::Offer(v));
    }
    notify(Message::State(Loading(0)));
    let raw = http::get(&url(v, MANIFEST), MAX_JSON, check)?;
    let sig = http::get(&url(v, SIGNATURE), 64, check)?;
    let verified = Manifest::verify(&raw, &sig, Some(v))?;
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
    pub ready: Option<Ready>,
    job: Option<Job>,
    watch: Option<guard::Watch>,
    manual: bool,
    schedule: Schedule,
}
impl Updates {
    pub fn new() -> Self {
        Self {
            state: Idle,
            auto: registry::auto_updates(),
            ready: None,
            job: None,
            watch: None,
            manual: false,
            schedule: Schedule::default(),
        }
    }
    pub fn locked(&self) -> bool {
        matches!(self.state, Preparing | Installing)
    }
    pub fn label(&self, en: bool) -> String {
        let l = |r, e| if en { e } else { r };
        match self.state {
            Offer(v) => format!("{} {v}", l("Скачать", "Download")),
            Checking => l("Проверяем…", "Checking…").into(),
            Loading(n) => format!("{} {n}%", l("Загрузка", "Downloading")),
            Verifying => l("Проверяем файл…", "Verifying file…").into(),
            Preparing | Installing => l("Установка…", "Installing…").into(),
            Confirm => l("Остановить и установить", "Stop and install").into(),
            _ if self.manual => l("Отменить ожидание", "Cancel pending install").into(),
            _ if self.ready.is_some() => {
                l("Установить и перезапустить", "Install and restart").into()
            }
            Failed(_) => l("Повторить проверку", "Try again").into(),
            _ => l("Проверить обновления", "Check for updates").into(),
        }
    }
    pub fn note(&self, en: bool, running: bool) -> String {
        let l = |r, e| if en { e } else { r };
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
                    Some(guard::Phase::Unknown) => l(
                        "Не удалось проверить процесс. Установка отложена.",
                        "Cannot confirm process status. Installation deferred.",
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
                            PostMessageW(addr as HWND, UPDATE, 0, 0);
                        }
                    }
                };
                let outcome = task(&token, &notify);
                notify(Message::Done(outcome));
            })
            .map_err(|_| Error::Busy)?;
        self.job = Some(Job {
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
    fn arm_timer(&self) {
        unsafe {
            KillTimer(self.h, TIMER);
            if self.suspended || self.updates.job.is_some() || self.updates.locked() {
                return;
            }
            if let Some(delay) = self.updates.schedule.delay(self.updates.auto, now()) {
                SetTimer(self.h, TIMER, (delay * 1000).max(1) as u32, None);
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
    pub fn update_boot(&mut self, boot: install::Boot, stage: Result<Option<Ready>>) {
        self.updates.schedule = self.store.schedule();
        self.updates.ready = stage.ok().flatten();
        self.updates.state = match boot {
            install::Boot::New(..) => Installed,
            install::Boot::Recovered(..) => Failed(Error::Rollback),
            _ => match stage {
                Ok(Some(_)) => Pending,
                Ok(None) => Idle,
                Err(e) => Failed(e),
            },
        };
        self.arm_timer();
        if matches!(boot, install::Boot::Normal) {
            self.consider_install();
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
            self.scheduled_check();
            self.consider_install();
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
        let cache = self.updates.schedule.clone();
        let result = self.updates.spawn(self.h, auto, move |token, notify| {
            if auto && !registry::auto_updates() {
                return Err(Error::Cancelled);
            }
            fetch(auto, requested, &cache, token, notify)
        });
        if let Err(e) = result {
            self.updates.schedule.failed(now());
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
        if let Offer(v) = self.updates.state {
            self.start_check(false, Some(v));
            return;
        }
        if self.updates.ready.is_none() {
            self.recheck();
            return;
        }
        if self.updates.manual {
            self.updates.reset_install();
            self.updates.state = Pending;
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
        self.updates.manual = true;
        if let Some(w) = self.updates.watch.as_mut() {
            w.manual = true;
        }
        self.consider_install();
        self.update_ui();
    }
    fn set_ready(&mut self, ready: Option<Ready>) {
        if self.updates.ready != ready {
            self.updates.reset_install();
            self.updates.ready = ready;
            self.damage_control(Control::Info);
        }
    }
    fn finish_fetch(&mut self, auto: bool, outcome: Result<Outcome>) -> State {
        match outcome {
            Ok(Outcome::Current) => {
                if self.updates.ready.is_some() {
                    Pending
                } else {
                    Current
                }
            }
            Ok(Outcome::Offer(v)) => Offer(v),
            Ok(Outcome::Existing(ready)) => {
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
                if matches!(e, Error::Signature | Error::Integrity | Error::Invalid)
                    && self.updates.ready.is_some_and(|r| r.validate().is_err())
                {
                    self.set_ready(None);
                }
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
                    self.record_schedule()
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
                        self.updates.state = self.finish_fetch(auto, result);
                        if !aborted {
                            if let Failed(e) = self.updates.state {
                                if let Error::RetryAfter(delay) = e {
                                    self.updates.schedule.fail_for(now(), delay)
                                } else {
                                    self.updates.schedule.failed(now())
                                }
                            } else {
                                self.updates.schedule.reset_retry()
                            }
                            self.record_schedule();
                        }
                        if self
                            .updates
                            .watch
                            .as_ref()
                            .is_some_and(|w| w.phase == guard::Phase::Unknown)
                        {
                            self.updates.watch = None;
                        }
                        self.consider_install();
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
        if self.running || self.suspended || !(manual || file.auto && self.updates.auto) {
            self.updates.watch = None;
            return;
        }
        if self.updates.locked() || self.updates.job.is_some() {
            return;
        }
        let target = &self.cfg.active().target;
        match permission(target, self.running, self.suspended, manual, false) {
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
        let allowed = match permission(&target, self.running, self.suspended, !automatic, false) {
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
                        install::launch(file, &target, automatic, automatic)?;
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
