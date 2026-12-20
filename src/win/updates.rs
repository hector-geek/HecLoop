use super::*;
use hecloop::{semver::Version, update::*};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{SystemTime, UNIX_EPOCH},
};
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Idle,
    Checking,
    Current,
    Offer(Version),
    Loading(u8),
    Pending(Version),
    Waiting,
    Preparing,
    Installed,
    Failed(Error),
}
use State::*;
enum Message {
    Progress(u8),
    Done(Result<Outcome>),
}
enum Outcome {
    Current,
    Offer(Version),
    Downloaded(Version, install::Staged),
}
struct Job {
    cancel: Arc<AtomicBool>,
    rx: mpsc::Receiver<Message>,
    auto: bool,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}
pub struct Updates {
    pub state: State,
    pub auto: bool,
    job: Option<Job>,
}
impl Updates {
    pub fn new() -> Self {
        Self {
            state: Idle,
            auto: registry::auto_updates(),
            job: None,
        }
    }
    pub fn label(&self, en: bool) -> String {
        let l = |r, e| if en { e } else { r };
        match self.state {
            Offer(v) => format!("{} {v}", l("Обновить до", "Update to")),
            Checking => l("Проверяем…", "Checking…").into(),
            Loading(n) => format!("{} {n}%", l("Загрузка", "Downloading")),
            Waiting | Preparing => l("Установка ожидает", "Install pending").into(),
            Failed(_) => l("Повторить проверку", "Try again").into(),
            Pending(v) => format!("{} {v}", l("Установить", "Install"),),
            _ => l("Проверить обновления", "Check for updates").into(),
        }
    }
    pub fn note(&self, en: bool) -> String {
        let s = match self.state {
            Idle => ("", ""),
            Checking => ("Запрос к GitHub Releases", "Contacting GitHub Releases"),
            Current => (
                "Установлена последняя версия",
                "You have the latest version",
            ),
            Loading(_) => (
                "Проверяем подпись и содержимое файла перед установкой.",
                "Verifying the signature and file before installation.",
            ),
            Offer(_) => (
                "Доступна новая стабильная версия.",
                "A new stable version is available.",
            ),
            Pending(_) => (
                "Проверено. Установка при следующем запуске или по кнопке выше.",
                "Verified. Install on next launch or use the button above.",
            ),
            Waiting => (
                "Остановите кликер для установки. Нажатия не возобновятся автоматически.",
                "Stop the clicker to install. Clicking will not restart automatically.",
            ),
            Preparing => (
                "Ожидаем отпускания клавиш…",
                "Waiting for held keys to be released…",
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
                Error::Rate => (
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
    fn start(&mut self, hwnd: HWND, auto: bool, requested: Option<Version>) {
        if self.job.is_some() {
            return;
        }
        let address = hwnd as usize;
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let work = move || {
            let notify = |message| {
                if tx.send(message).is_ok() {
                    unsafe {
                        PostMessageW(address as HWND, UPDATE, 0, 0);
                    }
                }
            };
            let check = |_: usize| {
                if stop.load(Ordering::Acquire) {
                    Err(Error::Cancelled)
                } else {
                    Ok(())
                }
            };
            let fetch = || {
                let v = if let Some(v) = requested {
                    v
                } else {
                    let api = http::get(LATEST, MAX_API, check)?;
                    let Some(v) = latest(&api)? else {
                        return Ok(Outcome::Current);
                    };
                    if !auto {
                        return Ok(Outcome::Offer(v));
                    }
                    v
                };
                let key = public_key(KEY)?;
                let raw = http::get(&url(v, MANIFEST), MAX_JSON, check)?;
                let sig = http::get(&url(v, SIGNATURE), 64, check)?;
                let verified = Manifest::verify(&raw, &sig, Some(v), &key)?;
                let mut progress = None;
                let bytes = http::get(&url(v, EXE), verified.size, |n| {
                    check(n)?;
                    let pct = (n * 100 / verified.size) as u8;
                    if progress != Some(pct) {
                        progress = Some(pct);
                        notify(Message::Progress(pct));
                    }
                    Ok(())
                })?;
                check(0)?;
                verified.check_exe(&bytes)?;
                Ok(Outcome::Downloaded(
                    verified.version,
                    install::Staged::write(&raw, &sig, &bytes)?,
                ))
            };
            notify(Message::Done(fetch()));
        };
        if std::thread::Builder::new()
            .name("Stable update".into())
            .spawn(work)
            .is_err()
        {
            self.state = Failed(Error::Busy);
        } else {
            self.job = Some(Job { cancel, rx, auto });
            self.state = if requested.is_some() {
                Loading(0)
            } else {
                Checking
            };
        }
    }
}
impl App {
    fn auto_check(&mut self, force: bool) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        match self.store.claim_check(now, force) {
            Ok(true) => self.updates.start(self.h, true, None),
            Err(_) => self.updates.state = Failed(Error::Storage),
            _ => {}
        }
    }
    pub fn update_boot(&mut self, boot: install::Boot, error: Option<Error>) {
        match boot {
            install::Boot::New(..) => self.updates.state = Installed,
            install::Boot::Recovered(..) => self.updates.state = Failed(Error::Rollback),
            _ if error.is_some() => self.updates.state = Failed(error.unwrap()),
            _ if self.updates.auto => self.auto_check(false),
            _ => {}
        }
    }
    pub fn change_auto(&mut self) {
        if self.updates.state == Preparing {
            return;
        }
        let on = !self.updates.auto;
        if self.store.set_updates(on).is_err() {
            self.updates.state = Failed(Error::Storage);
            return;
        }
        self.updates.auto = on;
        if on {
            if self.updates.state == Checking {
                self.updates.job = None;
            }
            if self.updates.job.is_none() && self.updates.state != Waiting {
                self.auto_check(true);
            }
        } else {
            if self.updates.job.as_ref().is_some_and(|j| j.auto) {
                self.updates.job = None;
                self.updates.state = Idle;
            }
            if matches!(self.updates.state, Pending(_)) {
                self.updates.state = Idle;
            }
            install::discard(true);
        }
    }
    pub fn check_or_install(&mut self) {
        match self.updates.state {
            Checking | Loading(_) | Waiting | Preparing => {}
            Offer(v) | Pending(v) => self.updates.start(self.h, false, Some(v)),
            _ => self.updates.start(self.h, false, None),
        }
    }
    pub fn update_event(&mut self) {
        while let Some(job) = self.updates.job.as_ref() {
            let auto = job.auto;
            match job.rx.try_recv() {
                Ok(Message::Progress(p)) => self.updates.state = Loading(p),
                Ok(Message::Done(outcome)) => {
                    self.updates.job = None;
                    self.updates.state = match outcome {
                        Ok(Outcome::Current) => Current,
                        Ok(Outcome::Offer(v)) => Offer(v),
                        Ok(Outcome::Downloaded(v, stage)) => {
                            if auto && !registry::auto_updates() {
                                Idle
                            } else if let Err(e) = stage.save(auto) {
                                Failed(e)
                            } else if auto {
                                Pending(v)
                            } else {
                                Waiting
                            }
                        }
                        Err(e) => Failed(e),
                    };
                    self.prepare_update();
                    break;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(_) => {
                    self.updates.job = None;
                    self.updates.state = Failed(Error::Offline);
                    break;
                }
            }
        }
        if self.info.is_some() {
            self.damage(self.layout.help());
        }
    }
    pub fn prepare_update(&mut self) {
        if self.updates.state == Waiting && !self.running {
            self.updates.state = Preparing;
            self.worker.send(worker::Command::PrepareInstall);
        }
    }
    pub fn released(&mut self) {
        if self.updates.state != Preparing || self.running {
            return;
        }
        self.commit_interval();
        self.remember();
        if !self.flush() {
            self.updates.state = Failed(Error::Storage);
        } else if let Err(e) = install::launch(false) {
            self.updates.state = Failed(e);
        } else {
            unsafe {
                self.tray.dismiss();
                self.hot.clear(self.h);
                self.tray.remove(self.h);
                DestroyWindow(self.h);
            }
            return;
        }
        install::discard(false);
        self.redraw();
    }
}
