//! The day on the user's data, as `App.xaml.cs` (`InitializeAsync`) composes it: the settings,
//! the diagnostic log under `<data>/logs`, the migrated ledger, the built-in source behind the
//! source router, the weekly recalculation and the tracking commands. Everything here runs on
//! the thread that owns the ledger connection; the Windows notifications reach it as calls.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::Context as _;
use bientot_core::accounting::WorkdayAccounting;
use bientot_core::corrections::ManualAdjustmentCommands;
use bientot_core::diagnostics::{
    DiagnosticEvent, DiagnosticLogLevel, DiagnosticLogOptions, DiagnosticValue, FailureCategory,
    LocalDiagnosticLogger,
};
use bientot_core::notifications::{NotificationCoordinator, NotificationSink};
use bientot_core::refresh::RefreshCoordinator;
use bientot_core::reviews::{
    FinishLongLockReviewCommand, LongLockReviewAdjustmentCommand, LongLockReviews,
    ManualResolution, ReviewError, adjustment_id_for, resolution_interval, resolution_of,
};
use bientot_core::routing::{self, ActivitySourceRouter, ActivitySourceSwitch, SwitchError};
use bientot_core::sources::{ActivityReadResult, ActivitySource};
use bientot_core::tracking::TrackingControl;
use bientot_core::weekly::{RunningDay, WeeklyRecalculation, WorkdayRefreshState};
use bientot_domain::accounting::{AdjustmentId, OperationKey, SessionState, TrackingState};
use bientot_domain::adjustments::ManualAdjustment;
use bientot_domain::configuration::{AppointmentProposal, Settings};
use bientot_domain::history::DailySummarySnapshot;
use bientot_domain::intervals::UtcInterval;
use bientot_domain::sources::ActivitySourceKind;
use bientot_domain::summaries::DailySummary;
use bientot_domain::time::{Clock, LocalWorkday, TimeZoneProvider, WorkdayCalendar};
use bientot_platform::PowerState;
use bientot_platform::activity::{BuiltInActivitySource, LastInputProbe};
use bientot_platform::lifecycle::{LifecycleEventRecorder, LifecycleHooks, LifecycleTransition};
use bientot_platform::power_history::{HistoryNames, PowerHistoryRead, PowerHistoryRecovery};
use bientot_platform::session_history::{SessionHistoryRead, SessionHistoryRecovery};
use bientot_store::activity::{
    ActivityError, ActivitySourceSelectionRepository, ActivitySpanRepository,
};
use bientot_store::adjustments::ManualAdjustmentRepository;
use bientot_store::app_state::{AppStateStore, ClosedCallouts};
use bientot_store::credit::WeeklyCreditRepository;
use bientot_store::data_directory::DataDirectory;
use bientot_store::history::DailySummaryRepository;
use bientot_store::notifications::NotificationReceiptRepository;
use bientot_store::reviews::LongLockResolutionRepository;
use bientot_store::sessions::SessionEventRepository;
use bientot_store::settings::{LoadedSettings, SaveSettingsError, SettingsSource, SettingsStore};
use jiff::Timestamp;
use jiff::civil::Date;
use rusqlite::Connection;

use crate::automatic::{self, CountedAbsence, TrustOffer};
use crate::diagnostics::error_kind;
use crate::ledger;
use crate::strings::{Key, Language};
use crate::tray_model::{ClosedReview, ReviewAction, ReviewCommand, ReviewSubject};
use crate::week::{WeekCommand, WeekTimeline};
use crate::widgets::Notice;
use crate::workday::{DayView, TrackingStatus};

/// What went wrong while WorkTime started, which the first flyout tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Announcement {
    /// Invalid settings were set aside for the defaults.
    SettingsRecovered,
    /// Windows refused to register WorkTime's toasts.
    NotificationsRefused,
    /// The import chosen before the restart replaced the history and settings.
    Imported,
    /// The import chosen before the restart could not be applied: nothing changed.
    ImportFailed,
}

impl Announcement {
    pub fn notice(self, language: Language) -> Notice {
        match self {
            Self::SettingsRecovered => {
                Notice::settings_recovered(language.text(Key::SettingsRecovered))
            }
            Self::NotificationsRefused => {
                Notice::warning(language.text(Key::NotificationRegistrationFailed))
            }
            Self::Imported => Notice::success(language.text(Key::TransferImported)),
            Self::ImportFailed => Notice::error(language.text(Key::TransferImportFailed)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackingCommand {
    Pause,
    Resume,
    Finish,
}

impl TrackingCommand {
    /// The pause toggle on a day in `state`: a paused or finished day resumes, as `CanResume`
    /// of `TrayCommandViewModel` says.
    pub fn toggling(state: TrackingState) -> Self {
        match state {
            TrackingState::Running => Self::Pause,
            TrackingState::Paused | TrackingState::Finished => Self::Resume,
        }
    }

    /// The state the command leaves the day in.
    pub fn outcome(self) -> TrackingState {
        match self {
            Self::Pause => TrackingState::Paused,
            Self::Resume => TrackingState::Running,
            Self::Finish => TrackingState::Finished,
        }
    }

    /// The command's word in the operation key, as `TrayOperationKeyFactory` writes it.
    fn name(self) -> &'static str {
        match self {
            Self::Pause => "pause",
            Self::Resume => "resume",
            Self::Finish => "finish",
        }
    }
}

/// Today's tracking as the shell offers it: its state, and whether today is a working day by
/// the calendar, as `App.xaml.cs` reads it at every refresh whatever the source publishes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tracking {
    state: TrackingState,
    working_day: bool,
}

impl Tracking {
    pub fn new(state: TrackingState, working_day: bool) -> Self {
        Self { state, working_day }
    }

    pub fn state(self) -> TrackingState {
        self.state
    }

    pub fn is_working_day(self) -> bool {
        self.working_day
    }

    /// Whether the pause toggle can run.
    pub fn can_toggle(self) -> bool {
        self.can(TrackingCommand::toggling(self.state))
    }

    /// Whether « Terminer » can run.
    pub fn can_finish(self) -> bool {
        self.can(TrackingCommand::Finish)
    }

    /// Whether « Corriger le temps… » can correct today, as `CanAddTime` of
    /// `TrayCommandViewModel` says: only on a working day.
    pub fn can_correct_time(self) -> bool {
        self.working_day
    }

    /// Only on a working day, as `MainWindow.UpdateCommands` of the .NET app enables Pause,
    /// Resume and Finish, and only when it changes the state, as `CanExecute` of
    /// `TrayCommandViewModel` says: a finished day cannot finish again.
    fn can(self, command: TrackingCommand) -> bool {
        self.working_day && command.outcome() != self.state
    }

    /// What a status bar says about it, as `TrackingText` of the .NET app.
    pub fn status(self) -> TrackingStatus {
        if self.working_day {
            TrackingStatus::Tracking(self.state)
        } else {
            TrackingStatus::DayOff
        }
    }
}

pub fn load_settings(directory: &DataDirectory) -> anyhow::Result<LoadedSettings> {
    let store = SettingsStore::new(directory.settings_file())?;
    store
        .load()
        .with_context(|| format!("cannot read {}", store.path().display()))
}

/// Opens the ledger of `directory`, the connection [`LiveHost::start`] takes.
pub fn open_ledger(directory: &DataDirectory) -> anyhow::Result<Connection> {
    let path = directory.database_file();
    bientot_store::database::open(&path)
        .with_context(|| format!("cannot open the ledger {}", path.display()))
}

pub struct LiveHost<'a> {
    directory: DataDirectory,
    connection: &'a Connection,
    clock: &'a dyn Clock,
    zones: &'a dyn TimeZoneProvider,
    settings: Settings,
    store: SettingsStore,
    app_state: AppStateStore,
    built_in: BuiltInActivitySource<'a>,
    logger: LocalDiagnosticLogger<'a>,
    coordinator: RefreshCoordinator<WorkdayRefreshState>,
    tracking: TrackingState,
    /// The latest adjustment of the published working day, which the tray offers to edit.
    latest_adjustment: Option<ManualAdjustment>,
    /// The last refresh recalculated the week: the stored week shows all recorded before it.
    recalculated: bool,
    /// `None` until Windows accepted to show WorkTime's toasts.
    notifications: Option<NotificationCoordinator<'a>>,
    notification_sink: Option<&'a dyn NotificationSink>,
    /// What went wrong while WorkTime started, for the first flyout to tell, in that order.
    announcements: Vec<Announcement>,
    /// The last refresh failed, see [`Self::refresh`].
    refresh_failed: bool,
    /// The local day the week was last recalculated on. Its publication is that day's summary,
    /// or the summary kept beside a source failure.
    recalculated_on: Option<Date>,
    /// The automatic counts and the appointments whose callout the user closed today, kept in
    /// `app-state.json` for the rest of the day.
    closed: ClosedCallouts,
    /// The user closed the notice of window mode, kept in `app-state.json` (FR-012).
    window_mode_notice_dismissed: bool,
    /// The spans of `app-state.json` in which the computer slept at unknown instants.
    unseen_sleep: Vec<UtcInterval>,
    /// The automatic counts whose save failed, not retried before WorkTime starts again.
    failed_counts: HashSet<AdjustmentId>,
    /// The earlier days of the week read for automatic counts, by the stored summary they had.
    scanned_days: HashMap<Date, String>,
    gains: ledger::GainsCache,
    /// Today as the last refresh calculated it, when only time passed since it was stored.
    running_day: RunningDay,
}

/// Whether a recalculation may keep today in memory while only time passes, see
/// [`WeeklyRecalculation::checkpointing`].
#[derive(Clone, Copy)]
enum Checkpoint {
    On,
    Off,
}

/// What a catch-up compares to tell whether the day shown changed.
#[derive(Clone, PartialEq, Eq)]
struct Snapshot {
    tracking: TrackingState,
    recalculated_on: Option<Date>,
    refresh_failed: bool,
    /// What the last publication shows, so that publishing the same summary again is no change.
    published: Option<WorkdayRefreshState>,
    recalculated: bool,
    latest_adjustment: Option<ManualAdjustment>,
}

/// The built-in source as the router reads it.
struct BuiltInSource<'s, 'a>(&'s BuiltInActivitySource<'a>);

impl ActivitySource for BuiltInSource<'_, '_> {
    fn read(&self, interval: UtcInterval) -> Result<ActivityReadResult, ActivityError> {
        let snapshot = self.0.read(interval)?;
        Ok(ActivityReadResult::Snapshot {
            coverage: snapshot.coverage,
            health: snapshot.health,
        })
    }
}

/// What a recorded lifecycle change asks of the host.
struct Hooks<'h, 'a> {
    built_in: &'h mut BuiltInActivitySource<'a>,
    settings: &'h Settings,
    logger: &'h mut LocalDiagnosticLogger<'a>,
    refresh: bool,
}

impl LifecycleHooks for Hooks<'_, '_> {
    fn power_changing(&mut self, state: PowerState) {
        if let Err(error) = self.built_in.observe_power(state, self.settings) {
            log_failure(self.logger, DiagnosticEvent::ActivitySamplingFailed, &error);
        }
    }

    fn refresh(&mut self) {
        self.refresh = true;
    }
}

impl<'a> LiveHost<'a> {
    /// Opens the day on `connection`, the ledger of `directory`. Settings never saved stand for
    /// the onboarding of R6 slice 8, which selects the built-in source: it is selected without
    /// saving them, so that the onboarding still shows then.
    pub fn start(
        directory: &DataDirectory,
        loaded: LoadedSettings,
        connection: &'a Connection,
        clock: &'a dyn Clock,
        zones: &'a dyn TimeZoneProvider,
        input: &'a dyn LastInputProbe,
    ) -> anyhow::Result<Self> {
        let logger = LocalDiagnosticLogger::new(
            directory.log_directory(),
            DiagnosticLogOptions::from_settings(loaded.settings.logging).unwrap_or_default(),
            clock,
        );
        bientot_store::database::migrate(connection)?;
        let announcements = match loaded.source {
            SettingsSource::Recovered { .. } => {
                vec![Announcement::SettingsRecovered]
            }
            SettingsSource::File | SettingsSource::Missing => Vec::new(),
        };
        let mut settings = loaded.settings;
        if loaded.source == SettingsSource::Missing {
            settings
                .activity_source
                .get_or_insert(ActivitySourceKind::BuiltIn);
        }
        let store = SettingsStore::new(directory.settings_file())?;
        let settings = routing::record_startup_selection(
            settings,
            &ActivitySourceSelectionRepository::new(connection, clock),
            &store,
            clock,
        )?;
        let mut host = Self {
            directory: directory.clone(),
            connection,
            clock,
            zones,
            settings,
            store,
            app_state: AppStateStore::new(directory.app_state_file())?,
            built_in: BuiltInActivitySource::new(
                input,
                ActivitySpanRepository::new(connection, clock),
                clock,
            ),
            logger,
            coordinator: RefreshCoordinator::new(),
            tracking: TrackingState::Running,
            latest_adjustment: None,
            recalculated: false,
            notifications: None,
            notification_sink: None,
            announcements,
            refresh_failed: false,
            recalculated_on: None,
            closed: ClosedCallouts::default(),
            window_mode_notice_dismissed: false,
            unseen_sleep: Vec::new(),
            failed_counts: HashSet::new(),
            scanned_days: HashMap::new(),
            gains: ledger::GainsCache::default(),
            running_day: RunningDay::default(),
        };
        host.tracking = host.with_tracking(|tracking| tracking.reconcile_current_state())?;
        host.restore_app_state();
        Ok(host)
    }

    /// The callouts the user closed earlier today and the notice of window mode once closed,
    /// before WorkTime started again.
    fn restore_app_state(&mut self) {
        match self.app_state.load() {
            Ok(state) => {
                self.closed = state.closed_callouts;
                self.window_mode_notice_dismissed = state.window_mode_notice_dismissed;
                self.unseen_sleep = state.unseen_sleep;
            }
            Err(error) => self.log(
                DiagnosticLogLevel::Warning,
                DiagnosticEvent::AppStateReadFailed,
                &[("kind", error_kind(error.kind()).into())],
            ),
        }
    }

    /// Keeps the callouts closed today in `app-state.json`, for the rest of the day.
    fn save_closed_callouts(&mut self) {
        let closed = self.closed.clone();
        if let Err(error) = self
            .app_state
            .update(|state| state.closed_callouts = closed)
        {
            log_failure(
                &mut self.logger,
                DiagnosticEvent::AppStateSaveFailed,
                &error,
            );
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn settings_file(&self) -> &Path {
        self.store.path()
    }

    /// The folder of the ledger and settings, which « Données » exports and imports into.
    pub fn data_directory(&self) -> &DataDirectory {
        &self.directory
    }

    /// Has the first flyout tell `announcement` after those of the start.
    pub fn announce(&mut self, announcement: Announcement) {
        self.announcements.push(announcement);
    }

    /// The local date of the last usage signal sent, `None` before the first one or while
    /// `app-state.json` cannot be read.
    pub fn usage_ping_last_sent(&self) -> Option<Date> {
        self.app_state
            .load()
            .ok()
            .and_then(|state| state.usage_ping_last_sent)
    }

    /// Where the date of the last usage signal sent is kept.
    pub fn app_state(&self) -> &AppStateStore {
        &self.app_state
    }

    pub fn today(&self) -> Date {
        self.clock
            .now()
            .to_zoned_datetime(self.zones.local().1)
            .date()
    }

    /// How long until the next midnight, where the next workday starts and a catch-up resets a
    /// finished day. `None` when the local zone does not resolve, or resolves that midnight no
    /// later than now.
    pub fn until_rollover(&self) -> Option<std::time::Duration> {
        let calendar = WorkdayCalendar::new(self.zones);
        let now = self.clock.now();
        let window = calendar.window(&calendar.workday(now)).ok()?;
        std::time::Duration::try_from(now.duration_until(window.end))
            .ok()
            .filter(|left| !left.is_zero())
    }

    /// Writes `settings` to `settings.json` and works on them from now on. Another activity
    /// source is recorded in the selection ledger from now, as the settings save it. The caller
    /// refreshes, so that the day shows them. A failure is logged with its kind.
    pub fn save_settings(&mut self, settings: &Settings) -> Result<(), SaveSettingsError> {
        let saved = match settings.activity_source {
            Some(source) if settings.activity_source != self.settings.activity_source => {
                ActivitySourceSwitch::new(
                    ActivitySourceSelectionRepository::new(self.connection, self.clock),
                    self.clock,
                )
                .select(
                    &self.settings,
                    source,
                    |_| settings.clone(),
                    |next| self.store.save(&next),
                )
                .map_err(|error| match error {
                    SwitchError::Save(error) => error,
                    SwitchError::InvalidSettings(errors) => SaveSettingsError::Invalid(errors),
                    SwitchError::Selections(error) => {
                        SaveSettingsError::Io(std::io::Error::other(error))
                    }
                })
                .map(drop)
            }
            _ => self.store.save(settings),
        };
        if let Err(error) = &saved {
            let kind = match error {
                SaveSettingsError::Invalid(_) => "invalid",
                SaveSettingsError::Io(error) => error_kind(error.kind()),
            };
            self.log(
                DiagnosticLogLevel::Error,
                DiagnosticEvent::SettingsSaveFailed,
                &[("kind", kind.into())],
            );
        }
        saved?;
        self.settings = settings.clone();
        // Turning an appointment automatic counts the absences already in its week.
        self.scanned_days.clear();
        // The reminders read the settings they were enabled with.
        if let Some(sink) = self.notification_sink {
            self.enable_notifications(sink);
        }
        Ok(())
    }

    pub fn tracking(&self) -> TrackingState {
        self.tracking
    }

    pub fn log(
        &mut self,
        level: DiagnosticLogLevel,
        event: DiagnosticEvent,
        properties: &[(&str, DiagnosticValue)],
    ) {
        let _ = self.logger.write(level, event.name(), properties);
    }

    /// Logs `event` with the error's type and message, as `FailureProperties` does.
    pub fn log_failure(&mut self, event: DiagnosticEvent, failure: impl Into<Failure>) {
        log_failure(&mut self.logger, event, failure);
    }

    /// The host refreshes after every command itself, so the control asks for nothing.
    fn with_tracking<T, E>(
        &self,
        command: impl FnOnce(&TrackingControl) -> Result<T, E>,
    ) -> Result<T, E> {
        command(&TrackingControl::new(
            SessionEventRepository::new(self.connection, self.clock),
            self.clock,
            self.zones,
            &|| {},
        ))
    }

    /// Records the power history of the current workday read by `read`, which runs on a
    /// thread of its own and is given up after [`PowerHistoryRecovery::READ_TIMEOUT`]. When the
    /// log `misses_sleep`, keeps this start and, on the first start since a boot the computer
    /// slept after at unknown instants, the span from that boot to now, for the week (D-026).
    pub fn recover_power_history(
        &mut self,
        names: HistoryNames,
        misses_sleep: bool,
        read: impl FnOnce(UtcInterval) -> PowerHistoryRead + Send + 'static,
    ) -> anyhow::Result<()> {
        let now = self.clock.now();
        let calendar = WorkdayCalendar::new(self.zones);
        let window = calendar.window(&calendar.workday(now))?;
        let history = PowerHistoryRecovery::new(
            SessionEventRepository::new(self.connection, self.clock),
            PowerHistoryRecovery::READ_TIMEOUT,
        )
        .recover(&window, read)?;
        if misses_sleep {
            self.keep_start(&history, now);
        }
        if let Some(reason) = history.reason(names) {
            let status = match history {
                PowerHistoryRead::Truncated => "Truncated",
                PowerHistoryRead::SleepUnknown { .. } => "SleepUnknown",
                _ => "Unavailable",
            };
            self.log(
                DiagnosticLogLevel::Warning,
                DiagnosticEvent::PowerHistoryRecoveryUnavailable,
                &[
                    ("status", status.into()),
                    ("reason", reason.as_str().into()),
                ],
            );
        }
        Ok(())
    }

    /// Keeps the start at `now` in `app-state.json`, and before it the unknown sleep `history`
    /// found, if any.
    fn keep_start(&mut self, history: &PowerHistoryRead, now: Timestamp) {
        let mut noted = Vec::new();
        let saved = self.app_state.update(|state| {
            if let PowerHistoryRead::SleepUnknown { since } = history {
                state.note_unseen_sleep(*since, now);
            }
            state.last_start = Some(now);
            noted.clone_from(&state.unseen_sleep);
        });
        match saved {
            Ok(()) => self.unseen_sleep = noted,
            Err(error) => log_failure(
                &mut self.logger,
                DiagnosticEvent::AppStateSaveFailed,
                &error,
            ),
        }
    }

    /// On the first start only, before any session state is recorded, records the session
    /// history `read` finds from the start of the current workday to now, which runs on a
    /// thread of its own and is given up after [`SessionHistoryRecovery::READ_TIMEOUT`]. The
    /// time the session was open meanwhile counts provisionally, to review.
    pub fn recover_session_history(
        &mut self,
        names: HistoryNames,
        read: impl FnOnce(UtcInterval) -> SessionHistoryRead + Send + 'static,
    ) -> anyhow::Result<()> {
        let events = SessionEventRepository::new(self.connection, self.clock);
        if events.has_session_state()? {
            return Ok(());
        }
        let calendar = WorkdayCalendar::new(self.zones);
        let now = self.clock.now();
        let window = calendar.window(&calendar.workday(now))?;
        let history = SessionHistoryRecovery::new(events, SessionHistoryRecovery::READ_TIMEOUT)
            .recover(&window, now, read);
        if let Some(reason) = history.reason(names) {
            self.log(
                DiagnosticLogLevel::Warning,
                DiagnosticEvent::SessionHistoryRecoveryUnavailable,
                &[("reason", reason.as_str().into())],
            );
        }
        Ok(())
    }

    /// Records the session state at startup and the power as active, then the session and power
    /// changes that arrived while WorkTime started, in the order they happened. The state
    /// `probe` reads, `None` when it gave up, is stamped with the instant before it runs, as
    /// `PrepareAsync` does. `arrived` is read only once the probe returned, so that it also
    /// yields the changes that came in during it.
    pub fn prepare_lifecycle(
        &mut self,
        probe: impl FnOnce() -> Option<SessionState>,
        arrived: impl Iterator<Item = LifecycleTransition>,
    ) {
        let probed_at = self.clock.now();
        let (zone_id, _) = self.zones.local();
        let session = probe();
        let mut hooks = Hooks {
            built_in: &mut self.built_in,
            settings: &self.settings,
            logger: &mut self.logger,
            refresh: false,
        };
        let prepared = session.is_some_and(|session| {
            LifecycleEventRecorder::new(SessionEventRepository::new(self.connection, self.clock))
                .prepare(session, probed_at, &zone_id, &mut hooks)
                .is_ok()
        });
        if !prepared {
            self.log(
                DiagnosticLogLevel::Warning,
                DiagnosticEvent::LifecycleCurrentProbeUnavailable,
                &[],
            );
        }
        let mut arrived: Vec<_> = arrived.collect();
        arrived.sort_by_key(|transition| transition.occurred_at);
        for transition in &arrived {
            self.record(transition);
        }
    }

    /// Records a lock, unlock, suspend or resume, then refreshes when the ledger changed.
    pub fn record_lifecycle(&mut self, transition: &LifecycleTransition) {
        if self.record(transition) {
            self.refresh();
        }
    }

    /// Records `transition`; true when it is new to the ledger.
    fn record(&mut self, transition: &LifecycleTransition) -> bool {
        let mut hooks = Hooks {
            built_in: &mut self.built_in,
            settings: &self.settings,
            logger: &mut self.logger,
            refresh: false,
        };
        let recorded =
            LifecycleEventRecorder::new(SessionEventRepository::new(self.connection, self.clock))
                .record(transition, &mut hooks);
        let refresh = hooks.refresh;
        if recorded.is_err() {
            self.log(
                DiagnosticLogLevel::Error,
                DiagnosticEvent::LifecycleRecordFailed,
                &[],
            );
        }
        refresh
    }

    /// The tick of the built-in source, every `IdleStateTracker::DEFAULT_POLL_INTERVAL`.
    pub fn poll(&mut self) {
        if let Err(error) = self.built_in.poll(&self.settings) {
            log_failure(
                &mut self.logger,
                DiagnosticEvent::ActivitySamplingFailed,
                &error,
            );
        }
    }

    /// Stores the settled boundary of the open activity span before the app quits, then today
    /// if the last refresh only kept it in memory.
    pub fn shut_down(&mut self) {
        if let Err(error) = self.built_in.end_observation() {
            log_failure(
                &mut self.logger,
                DiagnosticEvent::ActivitySamplingFailed,
                &error,
            );
        }
        if self.running_day.unstored().is_some() {
            self.recalculate_once(
                DiagnosticEvent::ShutdownRefreshFailed,
                false,
                Checkpoint::Off,
            );
        }
    }

    /// The periodic refresh: resets a finished day the clock has outlived, then recalculates
    /// the week and publishes today. A failure keeps the last publication, and the flyout tells
    /// it until a refresh succeeds.
    pub fn refresh(&mut self) {
        self.refresh_as(DiagnosticEvent::PeriodicRefreshFailed);
    }

    /// Reads the tracking state in effect now, resetting a finished day the clock has outlived.
    /// Then recalculates the week and publishes today only when:
    /// - the tracking state changed,
    /// - the week was last recalculated before today, or
    /// - the last refresh failed, so that every catch-up recalculates while it fails and notices
    ///   when the failure ended.
    ///
    /// A source that keeps failing the same day is read again by the periodic refresh only.
    /// A tracking state that cannot be read keeps the last publication and shows a failed
    /// refresh. True when what the day shows changed, as `Snapshot` lists it.
    pub fn catch_up(&mut self) -> bool {
        const FAILURE_EVENT: DiagnosticEvent = DiagnosticEvent::TrackingRefreshFailed;
        let before = self.snapshot();
        if !self.reconcile(FAILURE_EVENT) {
            self.refresh_failed = true;
        } else {
            let needs_recalculation = self.tracking != before.tracking
                || before.recalculated_on != Some(self.today())
                || before.refresh_failed;
            if needs_recalculation {
                self.recalculate(FAILURE_EVENT, false);
            }
        }
        self.snapshot() != before
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            tracking: self.tracking,
            recalculated_on: self.recalculated_on,
            refresh_failed: self.refresh_failed,
            published: self
                .coordinator
                .current()
                .map(|publication| publication.summary.clone()),
            recalculated: self.recalculated,
            latest_adjustment: self.latest_adjustment.clone(),
        }
    }

    fn refresh_as(&mut self, failure_event: DiagnosticEvent) {
        let reconciled = self.reconcile(failure_event);
        self.recalculate(failure_event, !reconciled);
    }

    /// Stores the tracking state in effect now, resetting a finished day the clock has outlived.
    /// False when it could not be read.
    fn reconcile(&mut self, failure_event: DiagnosticEvent) -> bool {
        match self.with_tracking(|tracking| tracking.reconcile_current_state()) {
            Ok(state) => {
                self.tracking = state;
                true
            }
            Err(error) => {
                log_failure(&mut self.logger, failure_event, &error);
                false
            }
        }
    }

    /// Recalculates the week and publishes today, then again once the absences of automatic
    /// appointments are counted. `failed` carries a failure of the step before.
    fn recalculate(&mut self, failure_event: DiagnosticEvent, failed: bool) {
        self.recalculate_once(failure_event, failed, Checkpoint::On);
        if !self.refresh_failed && self.count_automatically() {
            self.recalculate_once(failure_event, false, Checkpoint::On);
        }
    }

    /// « Compter automatiquement »: records the counts of the published day and of the earlier
    /// days of its week, where an absence that ended after its day or while WorkTime was not
    /// running waits, see [`automatic::counts`]. True when one was recorded.
    fn count_automatically(&mut self) -> bool {
        let mut counts = match self.published_summary() {
            Some(summary) if summary.workday().is_working_day() => {
                match ManualAdjustmentRepository::new(self.connection)
                    .read_for_workday(summary.workday())
                {
                    Ok(recorded) => automatic::counts(
                        summary.workday(),
                        summary.accounting(),
                        summary.computed_at(),
                        &self.settings.recurring_appointments,
                        &recorded,
                    ),
                    Err(error) => {
                        log_failure(
                            &mut self.logger,
                            DiagnosticEvent::AutomaticCountFailed,
                            &error,
                        );
                        Vec::new()
                    }
                }
            }
            _ => Vec::new(),
        };
        counts.extend(self.earlier_counts());
        let mut recorded = false;
        for count in counts {
            if self.failed_counts.contains(count.id()) {
                continue;
            }
            if self.save_adjustment(&count).is_ok() {
                recorded = true;
            } else {
                self.failed_counts.insert(count.id().clone());
            }
        }
        recorded
    }

    /// The counts of the days of the week before the published one. A day is read again only
    /// once its stored summary changed, or the appointments did.
    fn earlier_counts(&mut self) -> Vec<ManualAdjustment> {
        let appointments = &self.settings.recurring_appointments;
        let Some(today) = self
            .published_summary()
            .map(|summary| summary.workday().date)
        else {
            return Vec::new();
        };
        if !appointments.iter().any(|appointment| appointment.automatic) {
            return Vec::new();
        }
        let revisions = match DailySummaryRepository::new(self.connection).read_latest_week(today) {
            Ok(revisions) => revisions,
            Err(error) => {
                log_failure(
                    &mut self.logger,
                    DiagnosticEvent::AutomaticCountFailed,
                    &error,
                );
                return Vec::new();
            }
        };
        let read = |snapshot: &DailySummarySnapshot| {
            self.with_accounting(|accounting| {
                let context = accounting.capture_context();
                let calculation = accounting.calculate(snapshot.workday().date, &context)?;
                let current = calculation.summary_input.accounting();
                if current.timeline().window().workday != *snapshot.workday() {
                    return Ok(Vec::new());
                }
                let recorded = ManualAdjustmentRepository::new(self.connection)
                    .read_for_workday(snapshot.workday())?;
                anyhow::Ok(automatic::counts(
                    snapshot.workday(),
                    current,
                    context.observed_at,
                    appointments,
                    &recorded,
                ))
            })
        };
        let mut counts = Vec::new();
        let mut scanned = HashMap::new();
        let mut failures = Vec::new();
        for revision in &revisions {
            let snapshot = revision.snapshot();
            let date = snapshot.workday().date;
            if date >= today || !snapshot.workday().is_working_day() {
                continue;
            }
            let fingerprint = snapshot.input_fingerprint();
            if !snapshot.has_pending_review()
                || self.scanned_days.get(&date).map(String::as_str) == Some(fingerprint)
            {
                scanned.insert(date, fingerprint.to_owned());
                continue;
            }
            match read(snapshot) {
                Ok(found) => {
                    counts.extend(found);
                    scanned.insert(date, fingerprint.to_owned());
                }
                Err(error) => failures.push(error),
            }
        }
        for error in failures {
            log_failure(
                &mut self.logger,
                DiagnosticEvent::AutomaticCountFailed,
                Failure::of_anyhow(&error),
            );
        }
        self.scanned_days = scanned;
        counts
    }

    fn recalculate_once(
        &mut self,
        failure_event: DiagnosticEvent,
        mut failed: bool,
        checkpoint: Checkpoint,
    ) {
        self.recalculated_on = Some(self.today());
        let settings = self.settings.clone();
        let read_settings = move || settings.clone();
        let built_in = BuiltInSource(&self.built_in);
        let router = ActivitySourceRouter::new(
            ActivitySourceSelectionRepository::new(self.connection, self.clock),
            &built_in,
        );
        let accounting = WorkdayAccounting::new(
            &router,
            SessionEventRepository::new(self.connection, self.clock),
            ManualAdjustmentRepository::new(self.connection),
            self.clock,
            self.zones,
            &read_settings,
        );
        let store = WeeklyCreditRepository::new(self.connection);
        let weekly = WeeklyRecalculation::new(&accounting, &store);
        let weekly = match checkpoint {
            Checkpoint::On => weekly.checkpointing(&self.running_day),
            Checkpoint::Off => weekly,
        };
        // A source failure publishes the previous summary without storing the week again.
        self.recalculated = match self
            .coordinator
            .refresh(|previous| weekly.refresh(previous))
        {
            Ok(publication) => publication.summary.source_failure.is_none(),
            Err(error) => {
                failed = true;
                log_failure(&mut self.logger, failure_event, &error);
                false
            }
        };

        let workday = self
            .published_summary()
            .map(|summary| summary.workday().clone())
            .filter(|workday| workday.is_working_day());
        let latest = workday.map_or(Ok(None), |workday| {
            ManualAdjustmentCommands::new(
                &accounting,
                ManualAdjustmentRepository::new(self.connection),
            )
            .latest_active(&workday)
        });
        self.latest_adjustment = latest.unwrap_or_else(|error| {
            failed = true;
            log_failure(&mut self.logger, failure_event, &error);
            None
        });
        self.refresh_failed = failed;

        if let (Some(notifications), Some(publication)) =
            (&mut self.notifications, self.coordinator.current())
            && let Err(error) = notifications.observe(publication)
        {
            log_failure(
                &mut self.logger,
                DiagnosticEvent::NotificationFailed,
                &error,
            );
        }
    }

    /// Shows a toast through `sink` when a reminder of `settings.notifications` falls due.
    pub fn enable_notifications(&mut self, sink: &'a dyn NotificationSink) {
        self.notification_sink = Some(sink);
        let settings = self.settings.clone();
        self.notifications = Some(NotificationCoordinator::new(
            NotificationReceiptRepository::new(self.connection),
            sink,
            self.zones,
            Box::new(move || settings.clone()),
        ));
    }

    /// Windows refused to register WorkTime's toasts, as `error` says: logs it, and the first
    /// flyout tells it.
    pub fn notifications_refused<E: std::error::Error + 'static>(&mut self, error: &E) {
        log_failure(
            &mut self.logger,
            DiagnosticEvent::NotificationRegistrationFailed,
            error,
        );
        self.announcements.push(Announcement::NotificationsRefused);
    }

    /// What went wrong while WorkTime started: invalid settings restored to their defaults,
    /// then Windows notifications unavailable.
    pub fn announcements(&self) -> &[Announcement] {
        &self.announcements
    }

    pub fn refresh_failed(&self) -> bool {
        self.refresh_failed
    }

    /// The published day as plugins read it (FR-031), `None` before the first publication.
    #[cfg(feature = "plugins")]
    pub fn plugin_day(
        &self,
        language: bientot_plugin_api::Language,
    ) -> Option<bientot_plugin_api::DaySnapshot> {
        let summary = self.published_summary()?;
        let calendar = WorkdayCalendar::new(self.zones);
        let lunch = calendar
            .interval(
                summary.workday(),
                self.settings.lunch_start,
                self.settings.lunch_end,
            )
            .ok()?;
        Some(bientot_plugins::snapshot::build(
            &bientot_plugins::snapshot::DayInput {
                summary,
                tracking: self.tracking,
                working_day: summary.workday().is_working_day(),
                lunch,
                minimum: self.settings.minimum_effective_target,
                language,
            },
        ))
    }

    /// The summary last published, kept beside a source failure or not.
    fn published_summary(&self) -> Option<&DailySummary> {
        self.coordinator
            .current()
            .and_then(|publication| publication.summary.summary.as_ref())
    }

    /// The long locks of the published day that ended without the user saying what they were.
    pub fn closed_reviews(&self) -> Vec<ClosedReview> {
        let Some(summary) = self.published_summary() else {
            return Vec::new();
        };
        let workday = summary.workday();
        let zone = self
            .zones
            .get(&workday.time_zone_id)
            .unwrap_or_else(|_| self.zones.local().1);
        let local = |instant: jiff::Timestamp| instant.to_zoned_datetime(zone.clone()).time();
        let current = summary.accounting();
        current
            .pending_reviews()
            .iter()
            .filter(|review| !review.is_open)
            .map(|review| {
                let shown = resolution_interval(current, review.locked_episode)
                    .unwrap_or(review.locked_episode);
                ClosedReview {
                    workday: workday.clone(),
                    id: review.id.clone(),
                    locked_episode: review.locked_episode,
                    local_start: local(shown.start()),
                    local_end: local(shown.end()),
                    finish_at: local(review.locked_episode.start()),
                    subject: ReviewSubject::of(review, &self.settings.recurring_appointments),
                    duration: shown.duration(),
                }
            })
            .collect()
    }

    pub fn latest_adjustment(&self) -> Option<&ManualAdjustment> {
        self.latest_adjustment.as_ref()
    }

    /// The adjustment `id` of `workday` that « Modifier… » of the week opens, unless a later
    /// one replaced it.
    pub fn active_adjustment(
        &mut self,
        workday: &LocalWorkday,
        id: &AdjustmentId,
    ) -> Result<Option<ManualAdjustment>, Key> {
        let result = self.with_accounting(|accounting| {
            ledger::active_adjustment(workday, id, self.connection, accounting)
        });
        result.map_err(|refusal| {
            refusal.logged(|error| {
                log_failure(
                    &mut self.logger,
                    DiagnosticEvent::HistoryCommandFailed,
                    error,
                )
            })
        })
    }

    pub fn recalculated(&self) -> bool {
        self.recalculated
    }

    /// Resolves a long lock from the tray menu, then refreshes.
    pub fn resolve_review(&mut self, command: &ReviewCommand) {
        if let Err(error) = self.try_resolve_review(command) {
            log_failure(&mut self.logger, DiagnosticEvent::TrayCommandFailed, &error);
        }
        self.refresh_as(DiagnosticEvent::TrackingRefreshFailed);
    }

    /// `DailySummaryTrayCommandBuilder`: the review must still be one of the published day.
    fn try_resolve_review(&self, command: &ReviewCommand) -> Result<(), ReviewError> {
        let review = &command.review;
        let summary = self
            .published_summary()
            .filter(|summary| *summary.workday() == review.workday)
            .ok_or_else(|| ReviewError::LockedEpisodeChanged(review.id.clone()))?;
        let reviews = LongLockReviews::new(
            ManualAdjustmentRepository::new(self.connection),
            SessionEventRepository::new(self.connection, self.clock),
            LongLockResolutionRepository::new(self.connection),
        );
        let adjustment = |resolution| LongLockReviewAdjustmentCommand {
            adjustment_id: adjustment_id_for(&review.workday, &review.id, resolution),
            review_id: review.id.clone(),
            locked_episode: review.locked_episode,
            created_at: summary.computed_at(),
        };
        match command.action {
            ReviewAction::ConfirmWork => reviews
                .confirm_as_work(
                    summary.accounting(),
                    &adjustment(ManualResolution::ConfirmWork),
                )
                .map(drop),
            ReviewAction::Exclude => reviews
                .reclassify_as_not_work(
                    summary.accounting(),
                    &adjustment(ManualResolution::Exclude),
                )
                .map(drop),
            ReviewAction::FinishAtLockStart => reviews
                .finish_at_lock_start(
                    summary.accounting(),
                    &FinishLongLockReviewCommand {
                        review_id: review.id.clone(),
                        locked_episode: review.locked_episode,
                    },
                )
                .map(drop),
        }
    }

    /// The day's accounting on the ledger and the routed source, as a refresh reads it.
    fn with_accounting<R>(&self, run: impl FnOnce(&WorkdayAccounting) -> R) -> R {
        let settings = self.settings.clone();
        let read_settings = move || settings.clone();
        let built_in = BuiltInSource(&self.built_in);
        let router = ActivitySourceRouter::new(
            ActivitySourceSelectionRepository::new(self.connection, self.clock),
            &built_in,
        );
        run(&WorkdayAccounting::new(
            &router,
            SessionEventRepository::new(self.connection, self.clock),
            ManualAdjustmentRepository::new(self.connection),
            self.clock,
            self.zones,
            &read_settings,
        ))
    }

    /// The current week as the last refresh calculated it.
    pub fn week(&self) -> anyhow::Result<WeekTimeline> {
        let running_day = self.running_day.unstored();
        self.with_accounting(|accounting| {
            ledger::read_week(
                self.connection,
                accounting,
                &self.settings.recurring_appointments,
                running_day.as_ref(),
                self.clock,
                self.zones,
                &self.gains,
            )
            .map(|week| week.with_unseen_sleep(&self.unseen_sleep))
        })
    }

    /// Records a correction of the week. The caller refreshes, so that the week shows it.
    pub fn run_week_command(&mut self, command: &WeekCommand) -> Result<Vec<AdjustmentId>, Key> {
        let result = self.with_accounting(|accounting| {
            ledger::run(command, self.connection, accounting, self.clock)
        });
        result.map_err(|refusal| {
            refusal.logged(|error| {
                log_failure(
                    &mut self.logger,
                    DiagnosticEvent::HistoryCommandFailed,
                    error,
                )
            })
        })
    }

    /// The appointment to propose after a correction of `workday`, see [`ledger::proposal`].
    pub fn proposal(&self, workday: &LocalWorkday) -> Option<AppointmentProposal> {
        ledger::proposal(workday, &self.settings, self.connection, self.zones)
    }

    /// Records a correction of « Corriger le temps… ». The caller refreshes, so that the week
    /// and the day show it.
    pub fn save_adjustment(&mut self, adjustment: &ManualAdjustment) -> Result<AdjustmentId, Key> {
        let result = self
            .with_accounting(|accounting| ledger::save(adjustment, self.connection, accounting));
        result.map_err(|refusal| {
            refusal.logged(|error| {
                log_failure(&mut self.logger, DiagnosticEvent::AdjustmentFailed, error)
            })
        })
    }

    pub fn now(&self) -> Timestamp {
        self.clock.now()
    }

    /// The last refresh's publication, as the diagnostic snapshot reads it.
    pub fn refresh_state(&self) -> Option<&WorkdayRefreshState> {
        self.coordinator
            .current()
            .map(|publication| &publication.summary)
    }

    pub fn log_directory(&self) -> &Path {
        self.logger.directory()
    }

    pub fn zones(&self) -> &dyn TimeZoneProvider {
        self.zones
    }

    /// Pauses, resumes or finishes the day now, then refreshes.
    pub fn command(&mut self, command: TrackingCommand) {
        let key = OperationKey::new(format!(
            "tray:{}:{:032x}",
            command.name(),
            crate::random_id()
        ))
        .expect("the key starts with its lane");
        let recorded = self.with_tracking(|tracking| match command {
            TrackingCommand::Pause => tracking.pause(key),
            TrackingCommand::Resume => tracking.resume(key),
            TrackingCommand::Finish => tracking.finish(key),
        });
        if let Err(error) = recorded {
            log_failure(&mut self.logger, DiagnosticEvent::TrayCommandFailed, &error);
        }
        self.refresh_as(DiagnosticEvent::TrackingRefreshFailed);
    }

    /// The last publication in `language`; a day without a summary until a refresh succeeded.
    pub fn view(&self, language: Language) -> DayView {
        let unpublished = WorkdayRefreshState {
            summary: None,
            source_failure: None,
        };
        let state = self
            .coordinator
            .current()
            .map_or(&unpublished, |publication| &publication.summary);
        let mut view = DayView::present(state, &self.settings, &self.zones.local().1, language);
        view.named_review = self
            .closed_reviews()
            .into_iter()
            .filter(|review| !review.subject.is_lock())
            .min_by_key(|review| review.locked_episode.start());
        view.counted_absence = self.counted_absence();
        view.trust_offer = self.trust_offer();
        view
    }

    /// The corrections of the published working day.
    fn recorded_today(&self) -> Option<(&DailySummary, Vec<ManualAdjustment>)> {
        let summary = self
            .published_summary()
            .filter(|summary| summary.workday().is_working_day())?;
        let recorded = ManualAdjustmentRepository::new(self.connection)
            .read_for_workday(summary.workday())
            .ok()?;
        Some((summary, recorded))
    }

    /// The earliest absence of the day counted automatically, until the user closed its callout.
    fn counted_absence(&self) -> Option<CountedAbsence> {
        let (summary, recorded) = self.recorded_today()?;
        let workday = summary.workday();
        let zone = self
            .zones
            .get(&workday.time_zone_id)
            .unwrap_or_else(|_| self.zones.local().1);
        let local = |instant: Timestamp| instant.to_zoned_datetime(zone.clone()).time();
        automatic::in_effect(&recorded)
            .into_iter()
            .filter(|count| !self.closed.has_count(self.today(), count.id().as_str()))
            .filter_map(|count| {
                let interval = count.interval()?;
                let review = automatic::counted_review(count.id())?;
                let appointment = self
                    .settings
                    .recurring_appointments
                    .iter()
                    .find(|appointment| Some(appointment.id.as_str()) == review.appointment_id())
                    .map(|appointment| appointment.name.clone())
                    .unwrap_or_default();
                Some(CountedAbsence {
                    workday: workday.clone(),
                    adjustment_id: count.id().clone(),
                    interval,
                    local_start: local(interval.start()),
                    local_end: local(interval.end()),
                    duration: interval.duration(),
                    appointment,
                })
            })
            .min_by_key(|absence| absence.interval.start())
    }

    /// « Compter automatiquement à l’avenir » once the user confirmed an absence of an
    /// appointment today, at least the [`automatic::TRUST_STREAK`]th time in a row.
    fn trust_offer(&self) -> Option<TrustOffer> {
        let (summary, recorded) = self.recorded_today()?;
        recorded.iter().find_map(|adjustment| {
            let (review, resolution) = resolution_of(adjustment.id())?;
            let appointment = self
                .settings
                .recurring_appointments
                .iter()
                .find(|appointment| Some(appointment.id.as_str()) == review.appointment_id())?;
            if resolution != ManualResolution::ConfirmWork
                || !appointment.enabled
                || appointment.automatic
                || self.closed.has_offer(self.today(), &appointment.id)
            {
                return None;
            }
            let streak = automatic::streak(&appointment.id, summary.workday(), self.connection);
            (streak >= automatic::TRUST_STREAK).then(|| TrustOffer {
                appointment_id: appointment.id.clone(),
                appointment: appointment.name.clone(),
                weekday: appointment.weekday,
                streak,
            })
        })
    }

    /// « Ce n’était pas du travail » on an absence counted automatically: excludes it in place
    /// of its count, then refreshes.
    pub fn undo_count(&mut self, id: &AdjustmentId) {
        let undo = self.recorded_today().and_then(|(_, recorded)| {
            automatic::in_effect(&recorded)
                .into_iter()
                .find(|count| count.id() == id)
                .and_then(|count| automatic::undo(count, self.clock.now()))
        });
        if let Some(undo) = undo {
            let _ = self.save_adjustment(&undo);
        }
        self.refresh_as(DiagnosticEvent::TrackingRefreshFailed);
    }

    /// The cross of the callout of an absence counted automatically.
    pub fn hide_count(&mut self, id: &AdjustmentId) {
        if self.closed.close_count(self.today(), id.as_str()) {
            self.save_closed_callouts();
        }
    }

    /// Whether the user closed the notice of window mode, at this launch or an earlier one.
    pub fn window_mode_notice_dismissed(&self) -> bool {
        self.window_mode_notice_dismissed
    }

    /// « Compris » on the notice of window mode: it does not come back, even after a restart.
    pub fn dismiss_window_mode_notice(&mut self) {
        if std::mem::replace(&mut self.window_mode_notice_dismissed, true) {
            return;
        }
        if let Err(error) = self
            .app_state
            .update(|state| state.window_mode_notice_dismissed = true)
        {
            log_failure(
                &mut self.logger,
                DiagnosticEvent::AppStateSaveFailed,
                &error,
            );
        }
    }

    /// The cross of « Compter automatiquement à l’avenir », or the offer taken.
    pub fn hide_offer(&mut self, appointment_id: &str) {
        if self.closed.close_offer(self.today(), appointment_id) {
            self.save_closed_callouts();
        }
    }
}

/// What the log keeps of an error: its type, its message, which the log redacts, and its
/// category, which the diagnostic export keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    type_name: &'static str,
    message: String,
    category: FailureCategory,
}

impl Failure {
    /// An error `anyhow` carries, named as `anyhow::Error`, with the category of its chain.
    pub fn of_anyhow(error: &anyhow::Error) -> Self {
        Self {
            type_name: std::any::type_name::<anyhow::Error>(),
            message: error.to_string(),
            category: FailureCategory::of(error.as_ref()),
        }
    }
}

impl<E: std::error::Error + 'static> From<&E> for Failure {
    fn from(error: &E) -> Self {
        Self {
            type_name: std::any::type_name::<E>(),
            message: error.to_string(),
            category: FailureCategory::of(error),
        }
    }
}

impl From<&Failure> for Failure {
    fn from(failure: &Failure) -> Self {
        failure.clone()
    }
}

/// `FailureProperties` of `App.xaml.cs`, the error's type and its message, with its category.
fn log_failure(
    logger: &mut LocalDiagnosticLogger,
    event: DiagnosticEvent,
    failure: impl Into<Failure>,
) {
    let failure = failure.into();
    let _ = logger.write(
        DiagnosticLogLevel::Error,
        event.name(),
        &[
            ("exceptionType", failure.type_name.into()),
            ("message", failure.message.as_str().into()),
            ("failureCategory", failure.category.name().into()),
        ],
    );
}

#[cfg(test)]
mod tests;
