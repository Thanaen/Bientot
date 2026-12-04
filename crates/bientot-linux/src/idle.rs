//! How long the user has not touched the keyboard or the pointer (research.md, R6;
//! contracts/linux-backends.md, « Idle »).
//!
//! No single interface tells it on Linux. Each session type tries its backends in a fixed order
//! and keeps the first that answers; [`IdleProbe`] turns that backend's « idle for d » into the
//! reading Windows takes from `GetLastInputInfo`, so that `BuiltInActivitySource` and the
//! domain's tracker stay as they are. [`IdleWatch`] runs the probe on a thread of its own, for
//! the UI thread.

pub mod ext_idle;
pub mod screensaver;

#[cfg(target_os = "linux")]
mod mutter;
#[cfg(target_os = "linux")]
mod native;
#[cfg(target_os = "linux")]
mod xss;

#[cfg(target_os = "linux")]
pub use native::{Monotonic, SystemBackends};

use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use bientot_domain::sources::LastInputReading;
use bientot_platform::activity::{LastInputProbe, reading_from_idle};
use bientot_platform::system::SessionType;

/// A way to read the idle time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Backend {
    /// `ext_idle_notifier_v1`, on a Wayland connection of its own.
    ExtIdleNotify,
    MutterIdleMonitor,
    /// Cinnamon's Mutter fork, with the same interface under another name.
    MuffinIdleMonitor,
    /// `org.freedesktop.ScreenSaver.GetSessionIdleTime`, in the unit it was found to use.
    ScreenSaver,
    /// The X11 `MIT-SCREEN-SAVER` extension. Under XWayland it only sees the input sent to X
    /// clients, so a Wayland session never uses it.
    XScreenSaver,
}

impl Backend {
    /// The name the diagnostic log and export give it.
    pub fn name(self) -> &'static str {
        match self {
            Self::ExtIdleNotify => "ext-idle-notify-v1",
            Self::MutterIdleMonitor => "org.gnome.Mutter.IdleMonitor",
            Self::MuffinIdleMonitor => "org.cinnamon.Muffin.IdleMonitor",
            Self::ScreenSaver => "org.freedesktop.ScreenSaver",
            Self::XScreenSaver => "MIT-SCREEN-SAVER",
        }
    }
}

/// The backends a session tries, first to last. Without a display server there are none.
pub fn order(session: Option<SessionType>) -> &'static [Backend] {
    use Backend::*;
    match session {
        Some(SessionType::Wayland) => &[ExtIdleNotify, MutterIdleMonitor, ScreenSaver],
        Some(SessionType::X11) => &[XScreenSaver, MutterIdleMonitor, MuffinIdleMonitor],
        None => &[],
    }
}

/// The first backend of the session's order that `open` opens, with what it opened. The
/// backends after it are not tried.
pub fn select<T>(
    session: Option<SessionType>,
    mut open: impl FnMut(Backend) -> Option<T>,
) -> Option<(Backend, T)> {
    order(session)
        .iter()
        .find_map(|&backend| open(backend).map(|opened| (backend, opened)))
}

/// An open backend.
pub trait IdleReader: Send {
    /// How long since the last input at the monotonic instant `now`, or `None` once the backend
    /// stopped answering (its bus or compositor went away).
    fn idle(&mut self, now: Duration) -> Option<Duration>;
}

/// A backend as it opened.
pub struct Opened {
    pub reader: Box<dyn IdleReader>,
    /// False when an app that inhibits idle, such as a video call, holds the idle time at zero:
    /// version 1 of `ext_idle_notifier_v1`.
    pub inhibitor_blind: bool,
}

/// The backends of a machine.
pub trait Backends: Send {
    /// Opens `backend` when its probe passes.
    fn open(&mut self, backend: Backend) -> Option<Opened>;
}

/// `CLOCK_MONOTONIC`: the time since the boot, sleep excluded.
pub trait MonotonicClock: Send {
    fn now(&self) -> Duration;
}

/// What the diagnostic log says about the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdleNote {
    /// `idle.backend=<name>`, `none` when no backend answers: the first selection.
    Selected(Option<Backend>),
    /// `idle.backend_changed`: a later selection chose another backend, or none.
    Changed {
        from: Option<Backend>,
        to: Option<Backend>,
    },
    /// `idle.inhibitor_blind=false`: the backend just chosen counts an app that inhibits idle as
    /// activity.
    InhibitorsCount,
}

/// The last-input probe of a Linux session: the idle time of the selected backend at a
/// monotonic instant, as [`reading_from_idle`] gives it.
///
/// The selection runs when the probe is made, again at once when the backend in use stops
/// answering, and every [`RETRY`] while none answers. It may take a second or more (the
/// screensaver's unit check), and a read waits on a bus or a display server, so the UI thread
/// reads an [`IdleWatch`] instead.
pub struct IdleProbe<B, C> {
    session: Option<SessionType>,
    clock: C,
    selection: Mutex<Selection<B>>,
    log: Box<dyn Fn(IdleNote) + Send>,
}

struct Selection<B> {
    backends: B,
    chosen: Option<(Backend, Box<dyn IdleReader>)>,
    /// What the log last said was chosen; `None` before the first selection.
    logged: Option<Option<Backend>>,
    next_attempt: Duration,
}

/// How long a session without a backend waits before trying them all again.
pub const RETRY: Duration = Duration::from_secs(60);

impl<B: Backends, C: MonotonicClock> IdleProbe<B, C> {
    /// Selects the first backend of `session` that answers, and logs it with `log`.
    pub fn new(
        session: Option<SessionType>,
        backends: B,
        clock: C,
        log: impl Fn(IdleNote) + Send + 'static,
    ) -> Self {
        let probe = Self {
            session,
            clock,
            selection: Mutex::new(Selection {
                backends,
                chosen: None,
                logged: None,
                next_attempt: Duration::ZERO,
            }),
            log: Box::new(log),
        };
        let now = probe.clock.now();
        probe.lock().select(probe.session, now, &probe.log);
        probe
    }

    /// The backend in use, for the diagnostic export.
    pub fn backend(&self) -> Option<Backend> {
        self.lock().chosen.as_ref().map(|(backend, _)| *backend)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Selection<B>> {
        lock(&self.selection)
    }
}

impl<B: Backends> Selection<B> {
    fn select(&mut self, session: Option<SessionType>, now: Duration, log: &dyn Fn(IdleNote)) {
        let chosen = select(session, |backend| self.backends.open(backend));
        let backend = chosen.as_ref().map(|(backend, _)| *backend);
        let note = match self.logged.replace(backend) {
            None => Some(IdleNote::Selected(backend)),
            Some(from) if from != backend => Some(IdleNote::Changed { from, to: backend }),
            Some(_) => None,
        };
        if let Some(note) = note {
            log(note);
            if chosen
                .as_ref()
                .is_some_and(|(_, opened)| !opened.inhibitor_blind)
            {
                log(IdleNote::InhibitorsCount);
            }
        }
        self.chosen = chosen.map(|(backend, opened)| (backend, opened.reader));
        self.next_attempt = now + RETRY;
    }

    fn idle(&mut self, now: Duration) -> Option<Duration> {
        let (_, reader) = self.chosen.as_mut()?;
        let idle = reader.idle(now);
        if idle.is_none() {
            self.chosen = None;
            self.next_attempt = now;
        }
        idle
    }
}

impl<B: Backends, C: MonotonicClock> IdleProbe<B, C> {
    /// The monotonic instant now, and the idle time at it.
    fn idle(&self) -> Option<(Duration, Duration)> {
        let mut selection = self.lock();
        let now = self.clock.now();
        let idle = selection.idle(now).or_else(|| {
            if now < selection.next_attempt {
                return None;
            }
            selection.select(self.session, now, &self.log);
            selection.idle(now)
        })?;
        Some((now, idle))
    }
}

impl<B: Backends, C: MonotonicClock> LastInputProbe for IdleProbe<B, C> {
    fn read(&self) -> Option<LastInputReading> {
        self.idle().map(|(now, idle)| reading_from_idle(now, idle))
    }
}

/// How often an [`IdleWatch`] reads its probe until the app first reads the watch.
pub const UNTIL_ASKED: Duration = Duration::from_secs(1);

/// An [`IdleProbe`] made and read on a thread of its own, so that a read never waits on the
/// selection, a bus or a display server.
///
/// The app reads the watch once per `period`. The thread reads the probe once per period too,
/// a twentieth of a period before the app's next read: each read of the app sees the input up to
/// that long before it, and the thread wakes up once per period rather than every second
/// (docs/perf/wakeups-at-rest.md). It follows the app's last read, so it keeps in step when the
/// app's timer runs late or the app reads once more, on a resume. Until the app first reads, the
/// thread reads every [`UNTIL_ASKED`].
///
/// The thread keeps the monotonic instant of the last input it read, and [`LastInputProbe::read`]
/// gives the idle time from it at the instant of the read: input since the thread's last read
/// shows at its next. Until the first selection ends, and while no backend answers, `read`
/// gives `None`. Dropping the watch ends the thread once it is done with the backend.
pub struct IdleWatch<C> {
    clock: C,
    shared: Arc<Mutex<Shared>>,
    _stop: mpsc::Sender<()>,
}

/// What the thread and the app's reads share.
#[derive(Default)]
struct Shared {
    /// The monotonic instant of the last input the thread read.
    last_input: Option<Duration>,
    /// When the app last read the watch.
    asked: Option<Instant>,
}

impl<C: MonotonicClock + Clone + 'static> IdleWatch<C> {
    /// Starts the thread, which makes the probe as [`IdleProbe::new`] does, for an app that reads
    /// the watch once per `period`.
    pub fn new<B: Backends + 'static>(
        session: Option<SessionType>,
        backends: B,
        clock: C,
        period: Duration,
        log: impl Fn(IdleNote) + Send + 'static,
    ) -> std::io::Result<Self> {
        let shared = Arc::new(Mutex::new(Shared::default()));
        let (stop, stopped) = mpsc::channel();
        std::thread::Builder::new()
            .name("bientot-idle".into())
            .spawn({
                let clock = clock.clone();
                let shared = Arc::clone(&shared);
                move || {
                    let probe = IdleProbe::new(session, backends, clock, log);
                    loop {
                        let read = probe.idle().map(|(now, idle)| now.saturating_sub(idle));
                        let asked = {
                            let mut shared = lock(&shared);
                            shared.last_input = read;
                            shared.asked
                        };
                        let since_asked = asked.map(|asked| asked.elapsed());
                        let wait = until_next_read(period, since_asked);
                        if stopped.recv_timeout(wait) != Err(RecvTimeoutError::Timeout) {
                            return;
                        }
                    }
                }
            })?;
        Ok(Self {
            clock,
            shared,
            _stop: stop,
        })
    }
}

/// How long the thread waits after a read, when the app last read the watch `since_asked` ago:
/// until a twentieth of a `period` before the app's next read, counted from its last one, and at
/// least half a period, so that a read just before the app's never brings another just after it.
fn until_next_read(period: Duration, since_asked: Option<Duration>) -> Duration {
    let Some(since_asked) = since_asked else {
        return UNTIL_ASKED;
    };
    let period_ns = period.as_nanos().max(1);
    let lead_ns = period_ns / 20;
    let phase = since_asked.as_nanos() % period_ns;
    let to_target = (period_ns - lead_ns + period_ns - phase) % period_ns;
    let wait = if to_target < period_ns / 2 {
        to_target + period_ns
    } else {
        to_target
    };
    Duration::from_nanos(u64::try_from(wait).unwrap_or(u64::MAX))
}

impl<C: MonotonicClock> LastInputProbe for IdleWatch<C> {
    fn read(&self) -> Option<LastInputReading> {
        let mut shared = lock(&self.shared);
        shared.asked = Some(Instant::now());
        let last_input = shared.last_input?;
        let now = self.clock.now();
        Some(reading_from_idle(now, now.saturating_sub(last_input)))
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
