use bientot_domain::accounting::{AccountingLabel, RecordedTransition, SessionState};
use bientot_domain::adjustments::{AdjustmentKind, ManualClassification};
use bientot_domain::time::{FixedTimeZoneProvider, FrozenClock, SystemClock};
use bientot_platform::lifecycle::LifecycleChange;
use bientot_platform::power_history::{
    PowerBoundary, PowerBoundaryKind, PowerHistory, PowerHistoryInterval, PowerHistoryIntervalKind,
};
use bientot_platform::session_history::{
    SessionBoundary, SessionBoundaryKind, SessionHistory, SessionHistoryUnavailable,
};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};

use super::*;
use crate::demo::Typing;
use crate::strings::keep_together;
use crate::tray_model::{self, MenuEntry, MenuState};
use crate::week::{Answer, Gains, Lock, Recorded, SegmentId, SegmentKind, WeekState};
use crate::workday::SourceHint;

/// The names the Windows logs give the reasons, as the .NET app logged them.
const SYSTEM_LOG: HistoryNames = HistoryNames {
    log: "windows-system-log",
    history: "windows-power-history",
};
const WINLOGON_LOG: HistoryNames = HistoryNames {
    log: "windows-winlogon-log",
    history: "windows-session-history",
};

struct Machine {
    folder: tempfile::TempDir,
    connection: Connection,
    clock: FrozenClock,
    zones: FixedTimeZoneProvider,
}

impl Machine {
    /// Thursday 8 October 2026, 08:00 UTC, on a folder WorkTime never used.
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let connection = bientot_store::database::open(&folder.path().join("worktime.db")).unwrap();
        Self {
            folder,
            connection,
            clock: FrozenClock::new("2026-10-08T08:00:00Z".parse().unwrap()),
            zones: FixedTimeZoneProvider::new("UTC", TimeZone::UTC),
        }
    }

    fn directory(&self) -> DataDirectory {
        DataDirectory::from(self.folder.path().to_owned())
    }

    fn start(&self) -> LiveHost<'_> {
        let directory = self.directory();
        let loaded = load_settings(&directory).unwrap();
        LiveHost::start(
            &directory,
            loaded,
            &self.connection,
            &self.clock,
            &self.zones,
            &Typing,
        )
        .unwrap()
    }

    /// Samples every 5 s for `duration`, as the host's timer does.
    fn work(&self, host: &mut LiveHost, duration: SignedDuration) {
        let end = self.clock.now() + duration;
        while self.clock.now() < end {
            self.clock.advance(SignedDuration::from_secs(5));
            host.poll();
        }
    }

    fn log(&self) -> String {
        let Ok(files) = std::fs::read_dir(self.folder.path().join("logs")) else {
            return String::new();
        };
        files
            .map(|file| std::fs::read_to_string(file.unwrap().path()).unwrap())
            .collect()
    }
}

/// The kind the log gives a failure on a folder that stands where a file should be: Windows
/// refuses the access, the other systems say that it is a folder.
fn folder_kind(folder: &Path) -> &'static str {
    error_kind(std::fs::read(folder).unwrap_err().kind())
}

#[test]
fn a_first_start_selects_the_built_in_source_without_saving_the_settings() {
    let machine = Machine::new();
    let host = machine.start();
    assert_eq!(
        host.settings().activity_source,
        Some(ActivitySourceKind::BuiltIn)
    );
    let timeline = ActivitySourceSelectionRepository::new(&machine.connection, &machine.clock)
        .read_timeline(Timestamp::UNIX_EPOCH, None)
        .unwrap();
    assert_eq!(
        timeline
            .iter()
            .map(|selection| (selection.effective_from, selection.source))
            .collect::<Vec<_>>(),
        [(machine.clock.now(), ActivitySourceKind::BuiltIn)]
    );
    assert!(!machine.directory().settings_file().exists());
}

#[test]
fn the_day_is_recalculated_from_the_built_in_source() {
    let machine = Machine::new();
    let mut host = machine.start();
    host.poll();
    machine.work(&mut host, SignedDuration::from_mins(90));
    host.refresh();
    let day = host.view(Language::English);
    assert_eq!(day.source_hint, None);
    let worked = day.worked.unwrap();
    assert_eq!(
        (
            worked.worked.as_ref(),
            worked.target.map(|target| target.duration).as_deref()
        ),
        ("1h\u{a0}30m", Some("7h\u{a0}00m"))
    );
    assert_eq!(machine.log(), "");
}

/// The night before the first activity of the day is not unrecorded work (#301), though no
/// power history says the computer was off then.
#[test]
fn the_night_before_the_first_activity_is_not_unrecorded() {
    let machine = Machine::new();
    machine.clock.set("2026-10-08T09:30:00Z".parse().unwrap());
    let mut host = machine.start();
    host.poll();
    machine.work(&mut host, SignedDuration::from_mins(90));
    host.refresh();
    assert_eq!(host.view(Language::English).source_hint, None);
}

/// Paused from the start, the day holds no work: it has no arrival to leave the night out by, so
/// all of its unknown time is reported.
#[test]
fn a_day_without_work_reports_all_of_its_unrecorded_time() {
    let machine = Machine::new();
    machine.clock.set("2026-10-08T09:30:00Z".parse().unwrap());
    let mut host = machine.start();
    host.command(TrackingCommand::Pause);
    machine.work(&mut host, SignedDuration::from_mins(30));
    host.refresh();
    assert_eq!(
        host.view(Language::English)
            .source_hint
            .map(|hint| match hint {
                SourceHint::Unrecorded {
                    message, intervals, ..
                } => (message, intervals),
                other => panic!("not unrecorded time: {other:?}"),
            }),
        Some((
            "Unrecorded time · 9h\u{a0}30m, from 12:00\u{a0}AM to 9:30\u{a0}AM. Were you working?"
                .into(),
            vec![
                UtcInterval::new(
                    "2026-10-08T00:00:00Z".parse().unwrap(),
                    "2026-10-08T09:30:00Z".parse().unwrap()
                )
                .unwrap()
            ],
        ))
    );
}

/// WorkTime stopped from 10:00 to 11:00 after the day began: that hour is unrecorded, the night
/// before 09:30 is not.
#[test]
fn a_gap_after_the_first_activity_is_unrecorded() {
    let machine = Machine::new();
    machine.clock.set("2026-10-08T09:30:00Z".parse().unwrap());
    let mut host = machine.start();
    host.poll();
    machine.work(&mut host, SignedDuration::from_mins(30));
    machine.clock.set("2026-10-08T11:00:00Z".parse().unwrap());
    host.poll();
    machine.work(&mut host, SignedDuration::from_mins(30));
    host.refresh();
    assert_eq!(
        host.view(Language::English)
            .source_hint
            .map(|hint| match hint {
                SourceHint::Unrecorded {
                    message, intervals, ..
                } => (message, intervals),
                other => panic!("not unrecorded time: {other:?}"),
            }),
        Some((
            "Unrecorded time · 1h\u{a0}00m, from 10:00\u{a0}AM to 11:00\u{a0}AM. Were you working?"
                .into(),
            vec![
                UtcInterval::new(
                    "2026-10-08T10:00:00Z".parse().unwrap(),
                    "2026-10-08T11:00:00Z".parse().unwrap()
                )
                .unwrap()
            ],
        ))
    );
}

/// Unrecorded time under five minutes is not reported, as `SourceDiagnosticsPresenter` of the
/// .NET app leaves it out; from five minutes it is, to the minute as Début and Fin show it.
#[test]
fn unrecorded_time_is_reported_from_five_minutes() {
    for (resumed, hint) in [
        ("2026-10-08T08:34:59Z", None),
        (
            "2026-10-08T08:35:00Z",
            Some("Unrecorded time · 5m, from 8:30\u{a0}AM to 8:35\u{a0}AM. Were you working?"),
        ),
        (
            "2026-10-08T08:35:01Z",
            Some("Unrecorded time · 5m, from 8:30\u{a0}AM to 8:35\u{a0}AM. Were you working?"),
        ),
    ] {
        let machine = Machine::new();
        let mut host = machine.start();
        host.poll();
        // Work ends at 08:30, so resuming at 08:35:00 leaves exactly five minutes.
        machine.work(&mut host, SignedDuration::from_mins(30));
        machine.clock.set(resumed.parse().unwrap());
        host.poll();
        machine.work(&mut host, SignedDuration::from_mins(30));
        host.refresh();
        assert_eq!(
            host.view(Language::English)
                .source_hint
                .map(|hint| match hint {
                    SourceHint::Unrecorded { message, .. } => message.to_string(),
                    failure => panic!("not a failure: {failure:?}"),
                }),
            hint.map(str::to_owned),
            "resumed at {resumed}"
        );
    }
}

/// The night the power history recovered was off, not unknown: a start two minutes after the
/// boot leaves too little unrecorded time to report.
#[test]
fn a_start_shortly_after_a_recovered_boot_reports_no_unrecorded_time() {
    let machine = Machine::new();
    let mut host = machine.start();
    let boundary = |kind, source_key: &str, at: &str| PowerBoundary {
        kind,
        at: at.parse().unwrap(),
        source_key: source_key.to_owned(),
    };
    let boot = boundary(
        PowerBoundaryKind::Boot,
        "microsoft-windows-kernel-general:12:2",
        "2026-10-08T07:58:00Z",
    );
    let night = PowerHistoryInterval::new(
        PowerHistoryIntervalKind::PoweredOff,
        boundary(
            PowerBoundaryKind::Shutdown,
            "microsoft-windows-kernel-general:13:1",
            "2026-10-07T20:00:00Z",
        ),
        boot.clone(),
    )
    .unwrap();
    host.recover_power_history(SYSTEM_LOG, false, move |_| {
        PowerHistoryRead::Complete(PowerHistory {
            intervals: vec![night],
            boots: vec![boot],
        })
    })
    .unwrap();
    host.poll();
    machine.work(&mut host, SignedDuration::from_mins(90));
    host.refresh();
    assert_eq!(host.view(Language::English).source_hint, None);
    assert_eq!(machine.log(), "");
}

/// `MainWindow.UpdateCommands` of the .NET app only asks to resume on a working day. The
/// header says the day off: the status bar says nothing more, as for a pause.
#[test]
fn a_day_off_says_no_work_is_scheduled_whatever_the_tracking() {
    let machine = Machine::new();
    machine.clock.set("2026-10-10T08:00:00Z".parse().unwrap());
    let mut host = machine.start();
    host.poll();
    machine.work(&mut host, SignedDuration::from_mins(30));
    host.refresh();
    let day = host.view(Language::English);
    assert_eq!(day.status, "Non-working day");
    for tracking in [
        TrackingState::Running,
        TrackingState::Paused,
        TrackingState::Finished,
    ] {
        let shown = day.shown_while(tracking);
        assert_eq!(
            (
                shown.status.as_ref(),
                shown.headline.label.as_deref(),
                shown.headline.value.as_ref(),
            ),
            ("Non-working day", None, "No work scheduled"),
            "{tracking:?}"
        );
    }
}

/// Nothing is due on a day off: the time worked shows alone, with no target to reach. Its
/// activity is never credited, so half an hour at the keyboard still shows no time worked.
#[test]
fn a_day_off_shows_the_time_worked_without_a_target() {
    let machine = Machine::new();
    machine.clock.set("2026-10-10T08:00:00Z".parse().unwrap());
    let mut host = machine.start();
    host.poll();
    machine.work(&mut host, SignedDuration::from_mins(30));
    host.refresh();
    let shown = |language| {
        let day = host.view(language);
        let worked = day.worked.unwrap();
        (
            worked.label.to_string(),
            worked.worked.replace('\u{a0}', "_"),
            worked.target,
            day.tray_tooltip.replace('\u{a0}', "_"),
        )
    };
    assert_eq!(
        shown(Language::English),
        (
            "Time worked".to_owned(),
            "0m".to_owned(),
            None,
            "Non-working day · 0m · No work scheduled".to_owned()
        )
    );
    assert_eq!(
        shown(Language::French),
        (
            "Temps travaillé".to_owned(),
            "0_min".to_owned(),
            None,
            "Jour non ouvré · 0_min · Aucun travail prévu".to_owned()
        )
    );
}

#[test]
fn pause_resume_and_finish_are_recorded_then_shown() {
    let machine = Machine::new();
    let mut host = machine.start();
    assert_eq!(host.tracking(), TrackingState::Running);
    for (command, state) in [
        (TrackingCommand::Pause, TrackingState::Paused),
        (TrackingCommand::Resume, TrackingState::Running),
        (TrackingCommand::Finish, TrackingState::Finished),
    ] {
        machine.clock.advance(SignedDuration::from_mins(1));
        host.command(command);
        assert_eq!(host.tracking(), state);
    }
    assert_eq!(machine.log(), "");
}

#[test]
fn a_linux_power_history_names_its_own_log() {
    let machine = Machine::new();
    let mut host = machine.start();
    let boot_time = HistoryNames {
        log: "linux-boot-time",
        history: "linux-boot-time",
    };
    host.recover_power_history(boot_time, true, |_| PowerHistoryRead::Truncated)
        .unwrap();
    let log = machine.log();
    assert!(log.contains(r#""Event":"power_history.recovery_unavailable","Properties":{"status":"Truncated","reason":"linux-boot-time-record-limit"}"#), "{log}");
}

/// The boot time says the computer slept since 07:00 at instants it cannot tell: the first start
/// since then keeps the span to it for the week. A later start in the same boot keeps none, since
/// Bientôt may have seen that sleep; the next boot's first start keeps its own (D-026).
#[test]
fn a_sleep_the_boot_time_cannot_place_is_kept_on_the_first_start_since_the_boot() {
    let machine = Machine::new();
    let boot_time = HistoryNames {
        log: "linux-boot-time",
        history: "linux-boot-time",
    };
    let at = |text: &str| -> Timestamp { text.parse().unwrap() };
    let start = |since: Timestamp| {
        let mut host = machine.start();
        host.recover_power_history(boot_time, true, move |_| PowerHistoryRead::SleepUnknown {
            since,
        })
        .unwrap();
        host.app_state().load().unwrap()
    };
    let span = |since: &str, until: &str| UtcInterval::new(at(since), at(until)).unwrap();

    let state = start(at("2026-10-08T07:00:00Z"));
    let log = machine.log();
    assert!(log.contains(r#""Event":"power_history.recovery_unavailable","Properties":{"status":"SleepUnknown","reason":"linux-boot-time-sleep-unknown"}"#), "{log}");
    assert_eq!(
        state.unseen_sleep,
        [span("2026-10-08T07:00:00Z", "2026-10-08T08:00:00Z")]
    );
    assert_eq!(state.last_start, Some(at("2026-10-08T08:00:00Z")));

    machine.clock.advance(SignedDuration::from_hours(26));
    let state = start(at("2026-10-08T07:00:00Z"));
    assert_eq!(
        state.unseen_sleep,
        [span("2026-10-08T07:00:00Z", "2026-10-08T08:00:00Z")]
    );
    assert_eq!(state.last_start, Some(at("2026-10-09T10:00:00Z")));

    machine.clock.advance(SignedDuration::from_hours(1));
    let state = start(at("2026-10-09T10:30:00Z"));
    assert_eq!(
        state.unseen_sleep,
        [
            span("2026-10-08T07:00:00Z", "2026-10-08T08:00:00Z"),
            span("2026-10-09T10:30:00Z", "2026-10-09T11:00:00Z"),
        ]
    );
}

/// A start whose log never misses sleep, as Windows', keeps nothing in `app-state.json`.
#[test]
fn a_log_that_never_misses_sleep_keeps_no_start() {
    let machine = Machine::new();
    let mut host = machine.start();
    host.recover_power_history(SYSTEM_LOG, false, |_| PowerHistoryRead::Truncated)
        .unwrap();
    assert!(!machine.directory().app_state_file().exists());
}

#[test]
fn a_power_history_that_could_not_be_read_is_logged() {
    let machine = Machine::new();
    let mut host = machine.start();
    host.recover_power_history(SYSTEM_LOG, false, |_| PowerHistoryRead::Truncated)
        .unwrap();
    let log = machine.log();
    assert!(log.contains(r#""Level":"Warning","Event":"power_history.recovery_unavailable","Properties":{"status":"Truncated","reason":"windows-system-log-record-limit"}"#), "{log}");
}

/// The session unlocked at 06:00, read from the Windows logs, before Bientôt starts at 08:00.
fn unlocked_at_six(_: UtcInterval) -> SessionHistoryRead {
    SessionHistoryRead::Complete(SessionHistory {
        before_window: None,
        in_window: vec![SessionBoundary {
            kind: SessionBoundaryKind::Unlock,
            at: "2026-10-08T06:00:00Z".parse().unwrap(),
            source_key: "7".to_owned(),
        }],
    })
}

#[test]
fn the_session_before_the_first_start_is_rebuilt_to_review() {
    let machine = Machine::new();
    let mut host = machine.start();
    host.recover_session_history(WINLOGON_LOG, unlocked_at_six)
        .unwrap();
    host.prepare_lifecycle(|| Some(SessionState::Unlocked), std::iter::empty());
    host.poll();
    machine.work(&mut host, SignedDuration::from_mins(5));
    host.refresh();

    let reviews = host.closed_reviews();
    let [review] = reviews.as_slice() else {
        panic!("{reviews:?}");
    };
    assert_eq!(review.subject, ReviewSubject::RebuiltSession);
    assert_eq!(review.duration, SignedDuration::from_hours(2));
    assert_eq!(
        host.view(Language::French).named_review.as_ref(),
        Some(review)
    );
    assert_eq!(machine.log(), "");
}

#[test]
fn the_session_history_is_read_only_before_bientot_watched_the_session() {
    let machine = Machine::new();
    let mut host = machine.start();
    host.prepare_lifecycle(|| Some(SessionState::Locked), std::iter::empty());

    host.recover_session_history(WINLOGON_LOG, |_| panic!("read on a later start"))
        .unwrap();

    assert_eq!(machine.log(), "");
}

#[test]
fn a_session_history_that_could_not_be_read_is_logged() {
    let machine = Machine::new();
    let mut host = machine.start();
    host.recover_session_history(WINLOGON_LOG, |_| {
        SessionHistoryRead::Unavailable(SessionHistoryUnavailable::LogUnavailable)
    })
    .unwrap();
    let log = machine.log();
    assert!(log.contains(r#""Level":"Warning","Event":"session_history.recovery_unavailable","Properties":{"reason":"windows-winlogon-log-unavailable"}"#), "{log}");
}

/// A save that fails is logged with what kind of failure it was, from a fixed list: the error's
/// text can name the folder.
#[test]
fn a_settings_save_that_fails_is_logged_with_its_kind() {
    let machine = Machine::new();
    let mut host = machine.start();
    let valid = host.settings().clone();
    let invalid = Settings {
        lunch_end: jiff::civil::Time::constant(10, 0, 0, 0),
        ..valid.clone()
    };
    let file = machine.directory().settings_file();
    std::fs::create_dir(&file).unwrap();

    assert!(host.save_settings(&invalid).is_err());
    assert!(host.save_settings(&valid).is_err());

    let line = |kind: &str| {
        format!(
            r#"{{"TimestampUtc":"2026-10-08T08:00:00+00:00","Level":"Error","Event":"settings.save_failed","Properties":{{"kind":"{kind}"}}}}"#
        ) + "\n"
    };
    assert_eq!(machine.log(), line("invalid") + &line(folder_kind(&file)));
}

#[test]
fn an_app_state_that_cannot_be_read_at_start_is_logged_with_its_kind() {
    let machine = Machine::new();
    let file = machine.directory().app_state_file();
    std::fs::create_dir(&file).unwrap();

    machine.start();

    let kind = folder_kind(&file);
    assert_eq!(
        machine.log(),
        format!(
            r#"{{"TimestampUtc":"2026-10-08T08:00:00+00:00","Level":"Warning","Event":"app_state.read_failed","Properties":{{"kind":"{kind}"}}}}"#
        ) + "\n"
    );
}

#[test]
fn a_session_probe_that_gave_up_is_logged() {
    let machine = Machine::new();
    let mut host = machine.start();
    host.prepare_lifecycle(|| Some(SessionState::Unlocked), std::iter::empty());
    assert_eq!(machine.log(), "");
    host.prepare_lifecycle(|| None, std::iter::empty());
    let log = machine.log();
    assert!(
        log.contains(r#""Event":"lifecycle.current_probe_unavailable","Properties":null"#),
        "{log}"
    );
}

#[test]
fn an_unlock_that_arrives_while_the_probe_runs_follows_the_locked_state_it_read() {
    let machine = Machine::new();
    let mut host = machine.start();
    let probed_at = machine.clock.now();
    let unlocked_at = probed_at + SignedDuration::from_secs(2);
    let (window, arrived) = std::sync::mpsc::channel();
    host.prepare_lifecycle(
        || {
            machine.clock.advance(SignedDuration::from_secs(2));
            window
                .send(LifecycleTransition {
                    change: LifecycleChange::Session(SessionState::Unlocked),
                    occurred_at: machine.clock.now(),
                    time_zone_id: "UTC".into(),
                })
                .unwrap();
            machine.clock.advance(SignedDuration::from_secs(1));
            Some(SessionState::Locked)
        },
        arrived.try_iter(),
    );

    let calendar = WorkdayCalendar::new(&machine.zones);
    let window = calendar
        .window(&calendar.workday(machine.clock.now()))
        .unwrap();
    let history = SessionEventRepository::new(&machine.connection, &machine.clock)
        .read_for_accounting(&window)
        .unwrap();
    let sessions: Vec<_> = history
        .in_window()
        .iter()
        .filter_map(|transition| match transition {
            RecordedTransition::Session(session) => Some((session.occurred_at, session.state)),
            _ => None,
        })
        .collect();
    assert_eq!(
        sessions,
        [
            (probed_at, SessionState::Locked),
            (unlocked_at, SessionState::Unlocked)
        ]
    );
    assert_eq!(machine.log(), "");
}

/// Starts WorkTime this morning as a user who first started it last night and whose computer
/// slept through the night, so that the day holds no unknown time.
fn start_after_a_night_asleep(machine: &Machine) -> LiveHost<'_> {
    let morning = machine.clock.now();
    machine.clock.set("2026-10-07T22:00:00Z".parse().unwrap());
    machine.start().record_lifecycle(&change(
        machine,
        LifecycleChange::Power(PowerState::Suspended),
    ));
    machine.clock.set(morning);
    let mut host = machine.start();
    host.record_lifecycle(&change(machine, LifecycleChange::Power(PowerState::Active)));
    host
}

fn change(machine: &Machine, change: LifecycleChange) -> LifecycleTransition {
    LifecycleTransition {
        change,
        occurred_at: machine.clock.now(),
        time_zone_id: "UTC".into(),
    }
}

fn session(machine: &Machine, state: SessionState) -> LifecycleTransition {
    change(machine, LifecycleChange::Session(state))
}

#[test]
fn a_long_lock_that_ended_is_offered_for_review_then_excluded_from_work() {
    let machine = Machine::new();
    let mut host = start_after_a_night_asleep(&machine);
    host.prepare_lifecycle(|| Some(SessionState::Unlocked), std::iter::empty());
    host.poll();
    machine.work(&mut host, SignedDuration::from_mins(60));
    host.record_lifecycle(&session(&machine, SessionState::Locked));
    machine.clock.advance(SignedDuration::from_hours(2));
    host.record_lifecycle(&session(&machine, SessionState::Unlocked));
    machine.work(&mut host, SignedDuration::from_mins(5));
    host.refresh();

    let reviews = host.closed_reviews();
    let worked = |host: &LiveHost| host.view(Language::English).worked.unwrap().worked;
    assert_eq!(
        reviews
            .iter()
            .map(|review| (review.locked_episode.start(), review.locked_episode.end()))
            .collect::<Vec<_>>(),
        [(
            "2026-10-08T09:00:00Z".parse().unwrap(),
            "2026-10-08T11:00:00Z".parse().unwrap()
        )]
    );
    // Until it is reviewed, the lock counts as work.
    assert_eq!(worked(&host), "3h\u{a0}04m");

    host.resolve_review(&ReviewCommand {
        review: reviews[0].clone(),
        action: ReviewAction::Exclude,
    });

    assert_eq!(host.closed_reviews(), []);
    assert_eq!(worked(&host), "1h\u{a0}04m");
    assert_eq!(
        host.latest_adjustment().map(ManualAdjustment::kind),
        Some(&AdjustmentKind::Reclassification {
            interval: UtcInterval::new(
                "2026-10-08T09:00:00Z".parse().unwrap(),
                "2026-10-08T11:00:00Z".parse().unwrap()
            )
            .unwrap(),
            classification: ManualClassification::Excluded,
            confirms_review_id: None,
        })
    );
    assert_eq!(machine.log(), "");
}

/// The computer slept through « Réunion » from 10:00 to 11:00: the flyout asks about it, with
/// its name and how long it lasted, until it is answered.
#[test]
fn the_flyout_asks_about_an_absence_in_a_recurring_appointment() {
    let machine = Machine::new();
    let mut host = start_after_a_night_asleep(&machine);
    let mut settings = host.settings().clone();
    settings.recurring_appointments = vec![bientot_domain::configuration::RecurringAppointment {
        id: "thursday-1000".into(),
        name: "Réunion".into(),
        weekday: jiff::civil::Weekday::Thursday,
        start: jiff::civil::time(10, 0, 0, 0),
        end: jiff::civil::time(11, 0, 0, 0),
        enabled: true,
        since: Some(jiff::civil::date(2026, 10, 1)),
        alternate_weeks_from: None,
        automatic: false,
    }];
    host.save_settings(&settings).unwrap();
    host.prepare_lifecycle(|| Some(SessionState::Unlocked), std::iter::empty());
    host.poll();
    machine.work(&mut host, SignedDuration::from_mins(120));
    host.record_lifecycle(&change(
        &machine,
        LifecycleChange::Power(PowerState::Suspended),
    ));
    machine.clock.advance(SignedDuration::from_hours(1));
    host.record_lifecycle(&change(
        &machine,
        LifecycleChange::Power(PowerState::Active),
    ));
    machine.work(&mut host, SignedDuration::from_mins(5));
    host.refresh();

    let review = host.view(Language::French).named_review.unwrap();
    assert_eq!(
        review.subject,
        ReviewSubject::Appointment("Réunion".to_owned())
    );
    assert_eq!(review.duration, SignedDuration::from_hours(1));
    host.resolve_review(&ReviewCommand {
        review,
        action: ReviewAction::ConfirmWork,
    });
    assert_eq!(host.view(Language::French).named_review, None);
    assert_eq!(machine.log(), "");
}

/// Records the reminders the host shows.
#[derive(Default)]
struct Reminders(std::cell::RefCell<Vec<bientot_core::notifications::Notification>>);

impl NotificationSink for Reminders {
    fn show(
        &self,
        notification: &bientot_core::notifications::Notification,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.0.borrow_mut().push(notification.clone());
        Ok(())
    }
}

#[test]
fn the_completion_reminder_is_shown_once_the_minute_it_fell_due_has_passed() {
    let machine = Machine::new();
    let reminders = Reminders::default();
    let mut host = start_after_a_night_asleep(&machine);
    host.enable_notifications(&reminders);
    host.poll();
    // 08:00 to 14:50: 10 of the 7 hours are left.
    machine.work(&mut host, SignedDuration::from_mins(6 * 60 + 50));
    host.refresh();

    machine.work(&mut host, SignedDuration::from_mins(1));
    host.refresh();
    host.refresh();

    let shown: Vec<_> = reminders
        .0
        .borrow()
        .iter()
        .map(|reminder| (reminder.triggers.clone(), reminder.remaining_minutes()))
        .collect();
    assert_eq!(
        shown,
        [(
            [bientot_domain::notifications::NotificationTrigger::CompletionApproach].into(),
            9
        )]
    );
    assert_eq!(machine.log(), "");
}

/// The reminders the ledger holds as shown, whatever their trigger.
fn reserved_reminders(machine: &Machine) -> i64 {
    machine
        .connection
        .query_row("SELECT COUNT(*) FROM NotificationReceipt", [], |row| {
            row.get(0)
        })
        .unwrap()
}

/// Works through the minute the completion reminder falls due in, as the test above does.
fn work_until_the_completion_reminder_is_shown(machine: &Machine, host: &mut LiveHost) {
    host.poll();
    machine.work(host, SignedDuration::from_mins(6 * 60 + 50));
    host.refresh();
    machine.work(host, SignedDuration::from_mins(1));
    host.refresh();
    host.refresh();
}

/// A desktop that refused the notifications at start (no server answering on Linux, no
/// registered sender on Windows) leaves no reminder reserved in the ledger: none was shown.
#[test]
fn a_refused_registration_reserves_no_reminder_in_the_ledger() {
    let shown = Machine::new();
    let reminders = Reminders::default();
    let mut host = start_after_a_night_asleep(&shown);
    host.enable_notifications(&reminders);
    work_until_the_completion_reminder_is_shown(&shown, &mut host);
    assert_eq!(reminders.0.borrow().len(), 1);
    assert_eq!(reserved_reminders(&shown), 1);

    let refused = Machine::new();
    let mut host = start_after_a_night_asleep(&refused);
    host.notifications_refused(&"org.freedesktop.Notifications: refused");
    work_until_the_completion_reminder_is_shown(&refused, &mut host);

    assert_eq!(reserved_reminders(&refused), 0);
    assert!(
        refused.log().contains("notification.registration_failed"),
        "{}",
        refused.log()
    );
}

/// What the week window does with a command: record it, refresh, reload, then report.
fn run_from_week(host: &mut LiveHost, state: &mut WeekState, command: WeekCommand) {
    let result = host.run_week_command(&command);
    host.refresh();
    state.reload(host.week().unwrap(), host.recalculated());
    state.finished(result.map(|saved| {
        Recorded {
            saved,
            recalculated: host.recalculated(),
            proposal: command
                .counted_workday()
                .and_then(|workday| host.proposal(workday)),
        }
    }));
}

/// Today's slots left to settle. The days before WorkTime's first start are unknown time too.
fn pending_today(state: &WeekState) -> usize {
    state
        .timeline
        .day(state.timeline.today)
        .unwrap()
        .pending_count()
}

fn segment_of(state: &WeekState, kind: SegmentKind) -> SegmentId {
    let day = state.timeline.day(state.timeline.today).unwrap();
    day.segments
        .iter()
        .find(|segment| segment.kind == kind)
        .unwrap()
        .id(day.date)
}

#[test]
fn a_lock_that_ended_today_finishes_the_day_at_its_start_from_the_week() {
    let machine = Machine::new();
    let mut host = start_after_a_night_asleep(&machine);
    host.prepare_lifecycle(|| Some(SessionState::Unlocked), std::iter::empty());
    host.poll();
    machine.work(&mut host, SignedDuration::from_mins(60));
    host.record_lifecycle(&session(&machine, SessionState::Locked));
    machine.clock.advance(SignedDuration::from_hours(2));
    host.record_lifecycle(&session(&machine, SessionState::Unlocked));
    machine.work(&mut host, SignedDuration::from_mins(5));
    host.refresh();

    let mut state = WeekState::new(host.week().unwrap(), Language::English);
    state.open(segment_of(&state, SegmentKind::Review));
    let labels: Vec<_> = state
        .bubble()
        .unwrap()
        .actions
        .into_iter()
        .map(|action| action.label)
        .collect();
    assert_eq!(
        labels,
        [
            "Count as work",
            "Exclude from work",
            "Finish the day at\u{a0}09:00"
        ]
    );
    let command = state.choose(Answer::Finish).unwrap();
    machine.clock.advance(SignedDuration::from_mins(1));
    run_from_week(&mut host, &mut state, command);

    assert_eq!(
        state.info_bar().unwrap().message,
        "Day finished at\u{a0}09:00."
    );
    assert_eq!(host.closed_reviews(), []);
    assert_eq!(pending_today(&state), 0);
    assert_eq!(host.tracking(), TrackingState::Finished);
    assert_eq!(machine.log(), "");
}

/// Without a power history, the night before the first activity is unknown time: the week
/// starts the day at the arrival and asks only about the gap after it (#305).
#[test]
fn the_week_leaves_the_night_before_the_first_activity_out() {
    let machine = Machine::new();
    machine.clock.set("2026-10-08T09:30:00Z".parse().unwrap());
    let mut host = machine.start();
    host.poll();
    machine.work(&mut host, SignedDuration::from_mins(60));
    machine.clock.advance(SignedDuration::from_mins(30));
    machine.work(&mut host, SignedDuration::from_mins(30));
    host.refresh();

    let state = WeekState::new(host.week().unwrap(), Language::English);
    let day = state.timeline.day(state.timeline.today).unwrap();
    assert_eq!(
        day.segments
            .iter()
            .map(|segment| (segment.kind, segment.interval.start()))
            .collect::<Vec<_>>(),
        [
            (SegmentKind::Work, "2026-10-08T09:30:00Z".parse().unwrap()),
            (SegmentKind::Gap, "2026-10-08T10:30:00Z".parse().unwrap()),
            (SegmentKind::Work, "2026-10-08T11:00:05Z".parse().unwrap()),
        ]
    );
    assert_eq!(pending_today(&state), 1);
}

#[test]
fn a_gap_settled_from_the_week_is_withdrawn_by_undo() {
    let machine = Machine::new();
    let mut host = start_after_a_night_asleep(&machine);
    host.poll();
    machine.work(&mut host, SignedDuration::from_mins(60));
    // Nothing samples the activity for half an hour: unknown time.
    machine.clock.advance(SignedDuration::from_mins(30));
    machine.work(&mut host, SignedDuration::from_mins(30));
    host.refresh();

    let mut state = WeekState::new(host.week().unwrap(), Language::English);
    assert_eq!(pending_today(&state), 1);
    state.open(segment_of(&state, SegmentKind::Gap));
    let command = state.choose(Answer::Count).unwrap();
    machine.clock.advance(SignedDuration::from_mins(1));
    run_from_week(&mut host, &mut state, command);
    let bar = state.info_bar().unwrap();
    assert_eq!(
        bar.message,
        format!("09:00–09:30 counted as work ({}).", keep_together("30m"))
    );
    assert!(bar.can_undo);
    assert_eq!(pending_today(&state), 0);

    machine.clock.advance(SignedDuration::from_mins(1));
    let undo = state.undo().unwrap();
    run_from_week(&mut host, &mut state, undo);
    let bar = state.info_bar().unwrap();
    assert_eq!((bar.message.as_str(), bar.can_undo), ("Undone.", false));
    assert_eq!(pending_today(&state), 1);
    assert_eq!(machine.log(), "");
}

/// Works from 08:00 until `lock`, leaves the session locked until `unlock` (still locked when
/// `None`), then works five minutes more and refreshes.
fn lock_between<'m>(machine: &'m Machine, lock: &str, unlock: Option<&str>) -> LiveHost<'m> {
    let mut host = start_after_a_night_asleep(machine);
    host.prepare_lifecycle(|| Some(SessionState::Unlocked), std::iter::empty());
    host.poll();
    let lock: Timestamp = lock.parse().unwrap();
    machine.work(&mut host, lock.duration_since(machine.clock.now()));
    host.record_lifecycle(&session(machine, SessionState::Locked));
    match unlock {
        Some(unlock) => {
            machine.clock.set(unlock.parse().unwrap());
            host.record_lifecycle(&session(machine, SessionState::Unlocked));
            machine.work(&mut host, SignedDuration::from_mins(5));
        }
        None => machine.clock.advance(SignedDuration::from_mins(150)),
    }
    host.refresh();
    host
}

fn bubble_of_review(state: &mut WeekState) -> (String, Vec<(String, bool)>) {
    state.open(segment_of(state, SegmentKind::Review));
    let bubble = state.bubble().unwrap();
    (
        format!("{} · {}", bubble.title, bubble.duration),
        bubble
            .actions
            .into_iter()
            .map(|action| (action.label, action.enabled))
            .collect(),
    )
}

fn worked_today(host: &LiveHost) -> String {
    host.view(Language::English)
        .worked
        .unwrap()
        .worked
        .to_string()
}

#[test]
fn confirming_a_lock_across_lunch_shows_and_credits_the_whole_lock() {
    let machine = Machine::new();
    let mut host = lock_between(
        &machine,
        "2026-10-08T11:30:00Z",
        Some("2026-10-08T14:30:00Z"),
    );
    let mut state = WeekState::new(host.week().unwrap(), Language::English);
    let (subtitle, actions) = bubble_of_review(&mut state);
    assert_eq!(
        subtitle,
        format!("11:30–14:30 · {}", keep_together("3h 00m"))
    );
    assert_eq!(
        actions,
        [
            ("Count as work".to_owned(), true),
            ("Exclude from work".to_owned(), true),
            (
                format!("Finish the day at{}11:30", keep_together(" ")),
                true
            ),
        ]
    );

    let command = state.choose(Answer::Count).unwrap();
    machine.clock.advance(SignedDuration::from_mins(1));
    run_from_week(&mut host, &mut state, command);
    assert_eq!(
        state.info_bar().unwrap().message,
        "11:30–14:30 confirmed as work."
    );
    // 08:00 to 14:35, lunch included: the lock was confirmed whole. The 5 s before the first
    // sample after the unlock stay unknown.
    assert_eq!(worked_today(&host), keep_together("6h 34m"));
    assert_eq!(machine.log(), "");
}

/// The tray menu's submenus, each as its label and the labels of its items.
fn tray_submenus(host: &LiveHost, language: Language) -> Vec<(String, Vec<String>)> {
    let state = MenuState {
        tracking: Tracking::new(host.tracking(), true),
        reviews: host.closed_reviews(),
        has_latest_adjustment: host.latest_adjustment().is_some(),
    };
    tray_model::menu(&state, language)
        .into_iter()
        .filter_map(|entry| match entry {
            MenuEntry::Submenu { label, items } => Some((
                label,
                items
                    .into_iter()
                    .map(|item| match item {
                        MenuEntry::Item { label, .. } => label,
                        other => format!("{other:?}"),
                    })
                    .collect(),
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn the_tray_names_a_lock_across_lunch_by_the_whole_lock_as_the_week_view() {
    let machine = Machine::new();
    let host = lock_between(
        &machine,
        "2026-10-08T11:30:00Z",
        Some("2026-10-08T14:30:00Z"),
    );

    assert_eq!(
        tray_submenus(&host, Language::French),
        [(
            "Verrouillage à vérifier · 11:30–14:30".to_owned(),
            vec![
                "Oui, je travaillais".to_owned(),
                "Ce n’était pas du travail".to_owned(),
                "Terminer la journée à\u{a0}11:30".to_owned(),
            ]
        )]
    );
    assert_eq!(machine.log(), "");
}

#[test]
fn the_tray_offers_a_submenu_only_once_the_lock_is_over() {
    let going_on = Machine::new();
    let host = lock_between(&going_on, "2026-10-08T10:00:00Z", None);
    assert_eq!(tray_submenus(&host, Language::English), []);

    let over = Machine::new();
    let host = lock_between(&over, "2026-10-08T10:00:00Z", Some("2026-10-08T12:30:00Z"));
    assert_eq!(
        tray_submenus(&host, Language::English)
            .into_iter()
            .map(|(label, _)| label)
            .collect::<Vec<_>>(),
        ["Lock to review · 10:00\u{a0}AM–12:30\u{a0}PM"]
    );
    assert_eq!(going_on.log(), "");
    assert_eq!(over.log(), "");
}

#[test]
fn a_lock_that_started_during_lunch_finishes_the_day_at_its_start() {
    let machine = Machine::new();
    let mut host = lock_between(
        &machine,
        "2026-10-08T13:00:00Z",
        // Outside lunch for longer than the review threshold: not a late lunch (#136).
        Some("2026-10-08T15:40:00Z"),
    );
    let mut state = WeekState::new(host.week().unwrap(), Language::English);
    let (subtitle, actions) = bubble_of_review(&mut state);
    assert_eq!(
        subtitle,
        format!("13:00–15:40 · {}", keep_together("2h 40m"))
    );
    assert_eq!(
        actions[2],
        (
            format!("Finish the day at{}13:00", keep_together(" ")),
            true
        )
    );

    let command = state.choose(Answer::Finish).unwrap();
    machine.clock.advance(SignedDuration::from_mins(1));
    run_from_week(&mut host, &mut state, command);
    assert_eq!(
        state.info_bar().unwrap().message,
        format!("Day finished at{}13:00.", keep_together(" "))
    );
    assert_eq!(host.tracking(), TrackingState::Finished);
    // 08:00 to 13:00 at the keyboard, lunch included, then nothing after the lock.
    assert_eq!(worked_today(&host), keep_together("5h 00m"));
    assert_eq!(machine.log(), "");
}

#[test]
fn a_lock_still_going_on_into_lunch_cannot_be_answered_yet() {
    let machine = Machine::new();
    let mut host = lock_between(&machine, "2026-10-08T10:00:00Z", None);
    let mut state = WeekState::new(host.week().unwrap(), Language::English);
    let (subtitle, actions) = bubble_of_review(&mut state);
    assert_eq!(
        subtitle,
        // The lock goes on into lunch, which the day does not draw after it.
        format!("10:00–12:00 · {}", keep_together("2h 00m"))
    );
    assert_eq!(
        actions,
        [
            ("Count as work".to_owned(), false),
            ("Exclude from work".to_owned(), false),
        ]
    );
    assert_eq!(state.choose(Answer::Count), None);
    assert_eq!(state.choose(Answer::Finish), None);

    // The ledger refuses both: the lock has not ended.
    let workday = state
        .timeline
        .day(state.timeline.today)
        .unwrap()
        .figures
        .as_ref()
        .unwrap()
        .workday
        .clone();
    let review = bientot_domain::accounting::LongLockReviewId::new("session-lock:3").unwrap();
    for command in [
        WeekCommand::Range {
            workday: workday.clone(),
            ranges: vec![state.selection().unwrap().range],
            classification: ManualClassification::Credited,
        },
        WeekCommand::FinishAtLockStart { workday, review },
    ] {
        assert_eq!(
            host.run_week_command(&command),
            Err(Key::HistoryPeriodResolved)
        );
    }
}

/// The same lock confirmed as work three Thursdays in a row: the third result proposes an
/// appointment on its hours, and none once the user turned it down.
#[test]
fn the_third_thursday_corrected_alike_proposes_an_appointment() {
    let machine = Machine::new();
    let mut host = start_after_a_night_asleep(&machine);
    host.prepare_lifecycle(|| Some(SessionState::Unlocked), std::iter::empty());
    let mut proposals = Vec::new();
    for day in ["2026-10-08", "2026-10-15", "2026-10-22"] {
        let at = |time: &str| -> Timestamp { format!("{day}T{time}:00Z").parse().unwrap() };
        if day != "2026-10-08" {
            host.record_lifecycle(&change(
                &machine,
                LifecycleChange::Power(PowerState::Suspended),
            ));
            machine.clock.set(at("08:00"));
            host.record_lifecycle(&change(
                &machine,
                LifecycleChange::Power(PowerState::Active),
            ));
        }
        host.poll();
        machine.work(&mut host, at("14:02").duration_since(machine.clock.now()));
        host.record_lifecycle(&session(&machine, SessionState::Locked));
        machine.clock.set(at("15:56"));
        host.record_lifecycle(&session(&machine, SessionState::Unlocked));
        machine.work(&mut host, SignedDuration::from_mins(5));
        host.refresh();
        let mut state = WeekState::new(host.week().unwrap(), Language::French);
        state.open(segment_of(&state, SegmentKind::Review));
        let command = state.choose(Answer::Count).unwrap();
        run_from_week(&mut host, &mut state, command);
        proposals.push(state.proposal().cloned());
        machine.clock.set(at("18:00"));
    }

    assert_eq!(proposals[..2], [None, None]);
    let proposal = proposals[2].clone().expect("the third Thursday proposes");
    assert_eq!(
        (proposal.weekday, proposal.hours()),
        (
            jiff::civil::Weekday::Thursday,
            (
                jiff::civil::time(14, 0, 0, 0),
                jiff::civil::time(16, 0, 0, 0)
            )
        )
    );
    assert_eq!(proposal.alternate_weeks_from, None);
    assert_eq!(proposal.occurrences.len(), 3);

    let mut settings = host.settings().clone();
    settings
        .appointment_proposals
        .dismiss(proposal.dismissal(None), jiff::civil::date(2026, 10, 22));
    host.save_settings(&settings).unwrap();
    let workday = host
        .week()
        .unwrap()
        .day(jiff::civil::date(2026, 10, 22))
        .unwrap()
        .figures
        .as_ref()
        .unwrap()
        .workday
        .clone();
    assert_eq!(host.proposal(&workday), None);
    assert_eq!(machine.log(), "");
}

/// The Thursday 10:00–11:00 appointment, counted without asking when `automatic`.
fn thursday_meeting(automatic: bool) -> bientot_domain::configuration::RecurringAppointment {
    bientot_domain::configuration::RecurringAppointment {
        id: "thursday-1000".into(),
        name: "Réunion".into(),
        weekday: jiff::civil::Weekday::Thursday,
        start: jiff::civil::time(10, 0, 0, 0),
        end: jiff::civil::time(11, 0, 0, 0),
        enabled: true,
        since: Some(jiff::civil::date(2026, 9, 1)),
        alternate_weeks_from: None,
        automatic,
    }
}

/// Works from 08:00 to 10:00, sleeps through the meeting, then works five minutes more.
fn sleep_through_the_meeting(machine: &Machine, host: &mut LiveHost) {
    host.prepare_lifecycle(|| Some(SessionState::Unlocked), std::iter::empty());
    host.poll();
    machine.work(host, SignedDuration::from_mins(120));
    host.record_lifecycle(&change(
        machine,
        LifecycleChange::Power(PowerState::Suspended),
    ));
    machine.clock.advance(SignedDuration::from_hours(1));
    host.record_lifecycle(&change(machine, LifecycleChange::Power(PowerState::Active)));
    machine.work(host, SignedDuration::from_mins(5));
}

/// « Compter automatiquement »: the absence is counted as work once the user is back, the
/// flyout says so, and « Ce n’était pas du travail » takes the hour back, for good.
#[test]
fn an_automatic_appointment_counts_the_absence_once_the_user_is_back() {
    let machine = Machine::new();
    let mut host = start_after_a_night_asleep(&machine);
    let mut settings = host.settings().clone();
    settings.recurring_appointments = vec![thursday_meeting(true)];
    host.save_settings(&settings).unwrap();
    sleep_through_the_meeting(&machine, &mut host);
    host.refresh();

    let view = host.view(Language::French);
    assert_eq!(view.named_review, None);
    let counted = view.counted_absence.expect("the absence is counted");
    assert_eq!(counted.appointment, "Réunion");
    assert_eq!(counted.duration, SignedDuration::from_hours(1));
    assert_eq!(worked_today(&host), keep_together("3h 05m"));
    assert_eq!(
        pending_today(&WeekState::new(host.week().unwrap(), Language::French)),
        0
    );

    host.refresh();
    let recorded = ManualAdjustmentRepository::new(&machine.connection)
        .read_for_workday(&counted.workday)
        .unwrap();
    assert_eq!(recorded.len(), 1);

    host.undo_count(&counted.adjustment_id);
    assert_eq!(host.view(Language::French).counted_absence, None);
    assert_eq!(host.view(Language::French).named_review, None);
    assert_eq!(worked_today(&host), keep_together("2h 05m"));
    host.refresh();
    assert_eq!(worked_today(&host), keep_together("2h 05m"));
    assert_eq!(machine.log(), "");
}

/// Until the user is back, nothing is recorded: the absence stays counted for now.
#[test]
fn an_automatic_appointment_records_nothing_while_the_user_is_away() {
    let machine = Machine::new();
    let mut host = start_after_a_night_asleep(&machine);
    let mut settings = host.settings().clone();
    settings.recurring_appointments = vec![thursday_meeting(true)];
    host.save_settings(&settings).unwrap();
    host.prepare_lifecycle(|| Some(SessionState::Unlocked), std::iter::empty());
    host.poll();
    machine.work(&mut host, SignedDuration::from_mins(120));
    host.record_lifecycle(&change(
        &machine,
        LifecycleChange::Power(PowerState::Suspended),
    ));
    machine.clock.advance(SignedDuration::from_mins(30));
    host.refresh();

    assert_eq!(host.view(Language::French).counted_absence, None);
    let workday = host
        .week()
        .unwrap()
        .day(jiff::civil::date(2026, 10, 8))
        .unwrap()
        .figures
        .as_ref()
        .unwrap()
        .workday
        .clone();
    assert!(
        ManualAdjustmentRepository::new(&machine.connection)
            .read_for_workday(&workday)
            .unwrap()
            .is_empty()
    );
}

/// Thursday's adjustments, as the store holds them.
fn thursday_adjustments(machine: &Machine, host: &LiveHost) -> Vec<ManualAdjustment> {
    let workday = host
        .week()
        .unwrap()
        .day(jiff::civil::date(2026, 10, 8))
        .unwrap()
        .figures
        .as_ref()
        .unwrap()
        .workday
        .clone();
    ManualAdjustmentRepository::new(&machine.connection)
        .read_for_workday(&workday)
        .unwrap()
}

fn pending_on_thursday(host: &LiveHost) -> usize {
    host.week()
        .unwrap()
        .day(jiff::civil::date(2026, 10, 8))
        .unwrap()
        .pending_count()
}

/// Sleeps from the end of Thursday to 08:00 on Friday, then works five minutes.
fn sleep_until_friday(machine: &Machine, host: &mut LiveHost) {
    host.record_lifecycle(&change(
        machine,
        LifecycleChange::Power(PowerState::Suspended),
    ));
    machine.clock.set("2026-10-09T08:00:00Z".parse().unwrap());
    host.record_lifecycle(&change(machine, LifecycleChange::Power(PowerState::Active)));
    machine.work(host, SignedDuration::from_mins(5));
}

/// An absence left unanswered on Thursday counts once its appointment turns automatic on
/// Friday, and only once.
#[test]
fn turning_an_appointment_automatic_counts_the_absences_earlier_in_the_week() {
    let machine = Machine::new();
    let mut host = start_after_a_night_asleep(&machine);
    let mut settings = host.settings().clone();
    settings.recurring_appointments = vec![thursday_meeting(false)];
    host.save_settings(&settings).unwrap();
    sleep_through_the_meeting(&machine, &mut host);
    host.refresh();
    assert_eq!(pending_on_thursday(&host), 1);
    sleep_until_friday(&machine, &mut host);
    host.refresh();
    assert_eq!(pending_on_thursday(&host), 1);

    settings.recurring_appointments = vec![thursday_meeting(true)];
    host.save_settings(&settings).unwrap();
    host.refresh();
    host.refresh();

    let recorded = thursday_adjustments(&machine, &host);
    assert_eq!(recorded.len(), 1);
    assert!(
        recorded[0]
            .id()
            .as_str()
            .starts_with("appointment-auto:2026-10-08:")
    );
    assert_eq!(
        recorded[0].interval().map(|interval| interval.duration()),
        Some(SignedDuration::from_hours(1))
    );
    assert_eq!(pending_on_thursday(&host), 0);
    assert_eq!(host.view(Language::French).counted_absence, None);
    assert_eq!(machine.log(), "");
}

/// An absence in an automatic appointment that ends on the next day counts on its own day.
#[test]
fn an_absence_that_ends_the_next_day_counts_on_its_own_day() {
    let machine = Machine::new();
    let mut host = start_after_a_night_asleep(&machine);
    let mut settings = host.settings().clone();
    settings.recurring_appointments = vec![thursday_meeting(true)];
    host.save_settings(&settings).unwrap();
    host.prepare_lifecycle(|| Some(SessionState::Unlocked), std::iter::empty());
    host.poll();
    machine.work(&mut host, SignedDuration::from_mins(120));
    sleep_until_friday(&machine, &mut host);
    host.refresh();

    let recorded = thursday_adjustments(&machine, &host);
    assert_eq!(recorded.len(), 1, "{recorded:?}");
    assert_eq!(pending_on_thursday(&host), 0);
    assert_eq!(machine.log(), "");
}

/// The closed callout of an absence counted automatically stays closed, after a restart too.
#[test]
fn closing_the_callout_of_a_counted_absence_keeps_the_count() {
    let machine = Machine::new();
    let mut host = start_after_a_night_asleep(&machine);
    let mut settings = host.settings().clone();
    settings.recurring_appointments = vec![thursday_meeting(true)];
    host.save_settings(&settings).unwrap();
    sleep_through_the_meeting(&machine, &mut host);
    host.refresh();
    let counted = host.view(Language::French).counted_absence.unwrap();
    host.hide_count(&counted.adjustment_id);
    host.refresh();
    assert_eq!(host.view(Language::French).counted_absence, None);
    assert_eq!(worked_today(&host), keep_together("3h 05m"));

    drop(host);
    let mut host = machine.start();
    host.refresh();

    assert_eq!(host.view(Language::French).counted_absence, None);
    assert_eq!(machine.log(), "");
}

/// The fourth « Oui, je travaillais » in a row on the meeting offers to count it automatically,
/// once: closed, the offer stays closed, after a restart too.
#[test]
fn four_confirmations_in_a_row_offer_to_count_automatically() {
    let machine = Machine::new();
    let mut host = start_after_a_night_asleep(&machine);
    let mut settings = host.settings().clone();
    settings.recurring_appointments = vec![thursday_meeting(false)];
    host.save_settings(&settings).unwrap();
    host.prepare_lifecycle(|| Some(SessionState::Unlocked), std::iter::empty());
    let mut offers = Vec::new();
    for day in ["2026-10-08", "2026-10-15", "2026-10-22", "2026-10-29"] {
        let at = |time: &str| -> Timestamp { format!("{day}T{time}:00Z").parse().unwrap() };
        if day != "2026-10-08" {
            host.record_lifecycle(&change(
                &machine,
                LifecycleChange::Power(PowerState::Suspended),
            ));
            machine.clock.set(at("08:00"));
            host.record_lifecycle(&change(
                &machine,
                LifecycleChange::Power(PowerState::Active),
            ));
        }
        host.poll();
        machine.work(&mut host, at("10:00").duration_since(machine.clock.now()));
        host.record_lifecycle(&change(
            &machine,
            LifecycleChange::Power(PowerState::Suspended),
        ));
        machine.clock.set(at("11:00"));
        host.record_lifecycle(&change(
            &machine,
            LifecycleChange::Power(PowerState::Active),
        ));
        machine.work(&mut host, SignedDuration::from_mins(5));
        host.refresh();
        let review = host.view(Language::French).named_review.unwrap();
        host.resolve_review(&ReviewCommand {
            review,
            action: ReviewAction::ConfirmWork,
        });
        offers.push(host.view(Language::French).trust_offer);
        machine.clock.set(at("18:00"));
    }

    assert_eq!(offers[..3], [None, None, None]);
    let offer = offers[3].clone().expect("the fourth confirmation offers");
    assert_eq!(
        (offer.appointment_id.as_str(), offer.streak),
        ("thursday-1000", 4)
    );
    host.hide_offer(&offer.appointment_id);
    assert_eq!(host.view(Language::French).trust_offer, None);

    drop(host);
    let mut host = machine.start();
    host.refresh();

    assert_eq!(host.view(Language::French).trust_offer, None);
    assert_eq!(machine.log(), "");
}

/// Thursday's appointment absence as the week offers it.
fn thursday_absence(host: &LiveHost) -> Lock {
    host.week()
        .unwrap()
        .day(jiff::civil::date(2026, 10, 8))
        .unwrap()
        .segments
        .iter()
        .find_map(|segment| segment.review.clone())
        .expect("the absence awaits an answer")
}

/// An absence read while it goes on, then once it ended, is measured on the day as it stands
/// at each read, though its summary was not refreshed in between.
#[test]
fn an_absence_that_ended_since_the_last_refresh_offers_its_gains() {
    let machine = Machine::new();
    let mut host = start_after_a_night_asleep(&machine);
    let mut settings = host.settings().clone();
    settings.recurring_appointments = vec![thursday_meeting(false)];
    host.save_settings(&settings).unwrap();
    host.prepare_lifecycle(|| Some(SessionState::Unlocked), std::iter::empty());
    host.poll();
    machine.work(&mut host, SignedDuration::from_mins(120));
    host.record_lifecycle(&change(
        &machine,
        LifecycleChange::Power(PowerState::Suspended),
    ));
    machine.clock.advance(SignedDuration::from_hours(1));
    host.refresh();
    let away = thursday_absence(&host);
    assert!(away.is_open);
    assert_eq!(away.gains, None);

    host.record(&change(
        &machine,
        LifecycleChange::Power(PowerState::Active),
    ));
    machine.work(&mut host, SignedDuration::from_mins(5));
    let back = thursday_absence(&host);

    assert!(!back.is_open);
    assert_eq!(
        back.gains,
        Some(Gains {
            count: SignedDuration::ZERO,
            exclude: -SignedDuration::from_hours(1),
        })
    );
}

/// Works 9 h from now, refreshes, and leaves the clock 24 h after the start.
fn work_day(machine: &Machine, host: &mut LiveHost) {
    machine.work(host, SignedDuration::from_hours(9));
    host.refresh();
    machine.clock.advance(SignedDuration::from_hours(15));
}

/// The mean time of `refreshes` refreshes, 30 seconds apart.
fn time_refreshes(machine: &Machine, host: &mut LiveHost, refreshes: u32) -> std::time::Duration {
    let started = std::time::Instant::now();
    for _ in 0..refreshes {
        machine.clock.advance(SignedDuration::from_secs(30));
        host.refresh();
    }
    started.elapsed() / refreshes
}

/// Works 9 h from 08:00, earning credit, on each weekday of `weeks` weeks, refreshing at the end of each day, and
/// leaves the clock on the next Monday at 08:00.
fn work_weeks(machine: &Machine, host: &mut LiveHost, weeks: i64) {
    use jiff::civil::Weekday;
    let monday = machine.clock.now() + SignedDuration::from_hours(24 * 4);
    machine
        .clock
        .advance(monday.duration_since(machine.clock.now()));
    for _ in 0..weeks * 7 {
        let weekday = TimeZone::UTC.to_datetime(machine.clock.now()).weekday();
        if !matches!(weekday, Weekday::Saturday | Weekday::Sunday) {
            work_day(machine, host);
        } else {
            machine.clock.advance(SignedDuration::from_hours(24));
        }
    }
}

#[test]
fn a_refresh_on_a_day_off_that_changes_nothing_writes_nothing() {
    let machine = Machine::new();
    let mut host = machine.start();
    host.poll();
    work_weeks(&machine, &mut host, 1);
    // Saturday 10:00 of the week just worked.
    machine.clock.advance(SignedDuration::from_hours(-48 + 2));
    host.refresh();
    let changes = machine.connection.total_changes();

    for _ in 0..10 {
        machine.clock.advance(SignedDuration::from_secs(30));
        host.refresh();
    }

    assert_eq!(machine.connection.total_changes(), changes);
    let movements: i64 = machine
        .connection
        .query_row("SELECT COUNT(*) FROM CreditLedgerEntry;", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert!(
        movements > 0,
        "the week earned credit, so its ledger is not empty"
    );
}

/// What the periodic refresh writes at rest, see docs/perf/writes-at-rest.md. Run with
/// `cargo test --release -p bientot-app --lib measure_writes_at_rest -- --ignored --nocapture
/// --test-threads=1`.
#[test]
#[ignore = "a measurement, not a check"]
fn measure_writes_at_rest() {
    /// Bytes this process asked to write so far, on Linux.
    fn written() -> Option<u64> {
        std::fs::read_to_string("/proc/self/io")
            .ok()?
            .lines()
            .find_map(|line| line.strip_prefix("wchar: "))?
            .parse()
            .ok()
    }

    /// What runs every 30 s during a measurement.
    #[derive(Clone, Copy, PartialEq)]
    enum Load {
        /// The refresh alone, with no activity sampled in between.
        Refresh,
        /// The activity sampled every 5 s, as in the app, then the refresh.
        SampledRefresh,
        /// The samples alone, to tell what the sampler stores from what the refresh stores.
        Samples,
    }

    fn measure(machine: &Machine, host: &mut LiveHost, scenario: &str, load: Load) {
        const REFRESHES: u32 = 120;
        host.refresh();
        let changes = machine.connection.total_changes();
        let bytes = written();
        let elapsed = if load == Load::Refresh {
            time_refreshes(machine, host, REFRESHES)
        } else {
            let started = std::time::Instant::now();
            for _ in 0..REFRESHES {
                machine.work(host, SignedDuration::from_secs(30));
                if load == Load::SampledRefresh {
                    host.refresh();
                }
            }
            started.elapsed() / REFRESHES
        };
        let rows = f64::from(u32::try_from(machine.connection.total_changes() - changes).unwrap())
            / f64::from(REFRESHES);
        let bytes = bytes
            .zip(written())
            .map_or("n/a".to_owned(), |(before, after)| {
                ((after - before) / u64::from(REFRESHES)).to_string()
            });
        println!("| {scenario} | {rows:.2} | {bytes} | {elapsed:.2?} |");
    }

    let machine = Machine::new();
    let mut host = machine.start();
    host.poll();
    work_weeks(&machine, &mut host, 4);
    println!(
        "| Scenario | Rows changed per refresh | Bytes written per refresh | Time per refresh |"
    );
    println!("| --- | --- | --- | --- |");
    // Saturday 10:00 after the fourth week, whose credit is in the ledger.
    machine.clock.advance(SignedDuration::from_hours(-46));
    measure(
        &machine,
        &mut host,
        "Saturday, nothing changes",
        Load::Refresh,
    );
    // The next Monday, two hours into the day: `measure` ran for an hour.
    machine.clock.advance(SignedDuration::from_hours(45));
    machine.work(&mut host, SignedDuration::from_hours(2));
    measure(&machine, &mut host, "Monday, at work", Load::Refresh);
    // Wednesday, two hours into the day, after two days that earned credit.
    machine.work(&mut host, SignedDuration::from_hours(6));
    host.refresh();
    machine.clock.advance(SignedDuration::from_hours(15));
    work_day(&machine, &mut host);
    machine.work(&mut host, SignedDuration::from_hours(2));
    measure(&machine, &mut host, "Wednesday, at work", Load::Refresh);
    measure(
        &machine,
        &mut host,
        "Wednesday, at work, sampled every 5 s",
        Load::SampledRefresh,
    );
    measure(
        &machine,
        &mut host,
        "Wednesday, at work, the samples alone",
        Load::Samples,
    );
}

/// The periodic refresh on a long history, see docs/perf/long-history.md. Run with
/// `cargo test --release -p bientot-app --lib measure_refresh_on_a_long_history -- --ignored
/// --nocapture --test-threads=1`.
#[test]
#[ignore = "a measurement, not a check"]
fn measure_refresh_on_a_long_history() {
    const RUNS: usize = 5;
    println!("| Weeks of history | Time per refresh, median (range) |");
    println!("| --- | --- |");
    for weeks in [1, 26, 104] {
        let machine = Machine::new();
        let mut host = machine.start();
        host.poll();
        work_weeks(&machine, &mut host, weeks);
        // Wednesday of the next week, two hours into the day, after two days that earned credit.
        work_day(&machine, &mut host);
        work_day(&machine, &mut host);
        machine.work(&mut host, SignedDuration::from_hours(2));
        host.refresh();
        let mut times: Vec<_> = (0..RUNS)
            .map(|_| time_refreshes(&machine, &mut host, 60))
            .collect();
        times.sort();
        println!(
            "| {weeks} | {:.2?} ({:.2?} to {:.2?}) |",
            times[RUNS / 2],
            times[0],
            times[RUNS - 1]
        );
    }
}

/// Today's latest stored revision and the instant it was calculated at.
fn stored_today(machine: &Machine) -> (i64, Timestamp) {
    let today = WorkdayCalendar::new(&machine.zones)
        .workday(machine.clock.now())
        .date;
    let head = DailySummaryRepository::new(&machine.connection)
        .read_latest(today)
        .unwrap()
        .expect("today was stored");
    (head.revision(), head.snapshot().computed_at())
}

/// Works `refreshes` periods of 30 s, sampling every 5 s and refreshing at the end of each.
/// Returns the rows the refreshes changed, leaving out what the samples stored.
fn work_refreshing(machine: &Machine, host: &mut LiveHost, refreshes: u32) -> u64 {
    let mut changed = 0;
    for _ in 0..refreshes {
        machine.work(host, SignedDuration::from_secs(30));
        let before = machine.connection.total_changes();
        host.refresh();
        changed += machine.connection.total_changes() - before;
    }
    changed
}

#[test]
fn refreshes_compile_no_statement_once_warm() {
    use rusqlite::hooks::{AuthContext, Authorization};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    // SQLite asks the authorizer while it compiles a statement, never when it runs one.
    let counting = Arc::new(AtomicBool::new(false));
    let compiled = Arc::new(AtomicUsize::new(0));
    let mut machine = Machine::new();
    machine
        .connection
        .authorizer(Some({
            let (counting, compiled) = (Arc::clone(&counting), Arc::clone(&compiled));
            move |_: AuthContext<'_>| {
                if counting.load(Ordering::Relaxed) {
                    compiled.fetch_add(1, Ordering::Relaxed);
                }
                Authorization::Allow
            }
        }))
        .expect("the authorizer is set");
    let mut host = machine.start();
    host.poll();
    machine.work(&mut host, SignedDuration::from_hours(2));
    // Six minutes, so that today is stored once and every statement of a working stretch has run.
    work_refreshing(&machine, &mut host, 12);

    counting.store(true, Ordering::Relaxed);
    work_refreshing(&machine, &mut host, 12);

    assert_eq!(compiled.load(Ordering::Relaxed), 0);
}

#[test]
fn a_steady_working_stretch_stores_today_once_every_five_minutes() {
    let machine = Machine::new();
    let mut host = machine.start();
    host.poll();
    machine.work(&mut host, SignedDuration::from_hours(2));
    host.refresh();
    let (revision, stored_at) = stored_today(&machine);
    assert_eq!(stored_at, machine.clock.now());

    assert_eq!(
        work_refreshing(&machine, &mut host, 9),
        0,
        "the refreshes of four and a half minutes of work change no row"
    );
    assert_eq!(stored_today(&machine), (revision, stored_at));

    assert!(work_refreshing(&machine, &mut host, 1) > 0);
    assert_eq!(
        stored_today(&machine),
        (revision + 1, machine.clock.now()),
        "the copy five minutes old is stored again"
    );

    work_refreshing(&machine, &mut host, 20);
    assert_eq!(stored_today(&machine).0, revision + 3);
}

#[test]
fn a_lock_stores_today_at_the_next_refresh() {
    let machine = Machine::new();
    let mut host = machine.start();
    host.prepare_lifecycle(|| Some(SessionState::Unlocked), std::iter::empty());
    host.poll();
    machine.work(&mut host, SignedDuration::from_hours(2));
    host.refresh();
    work_refreshing(&machine, &mut host, 2);
    let (revision, _) = stored_today(&machine);

    host.record_lifecycle(&session(&machine, SessionState::Locked));
    machine.clock.advance(SignedDuration::from_secs(30));
    host.refresh();

    assert_eq!(stored_today(&machine), (revision + 1, machine.clock.now()));
}

#[test]
fn the_week_shows_today_as_the_last_refresh_calculated_it() {
    let machine = Machine::new();
    let mut host = machine.start();
    host.poll();
    machine.work(&mut host, SignedDuration::from_hours(2));
    host.refresh();
    let (_, stored_at) = stored_today(&machine);
    work_refreshing(&machine, &mut host, 4);
    assert_eq!(
        stored_today(&machine).1,
        stored_at,
        "the refreshes kept today in memory"
    );

    let week = host.week().unwrap();
    let today = week.days.iter().find(|day| day.is_today).unwrap();
    let drawn_to = today
        .segments
        .iter()
        .map(|segment| segment.interval.end())
        .max()
        .unwrap();
    assert_eq!(drawn_to, machine.clock.now());
}

#[test]
fn quitting_stores_today_that_only_the_last_refresh_knew() {
    let machine = Machine::new();
    let mut host = machine.start();
    host.poll();
    machine.work(&mut host, SignedDuration::from_hours(2));
    host.refresh();
    let (revision, _) = stored_today(&machine);
    work_refreshing(&machine, &mut host, 3);

    host.shut_down();

    assert_eq!(stored_today(&machine), (revision + 1, machine.clock.now()));
}

#[test]
fn a_clock_moved_back_before_today_kept_in_memory_fails_the_refresh() {
    let machine = Machine::new();
    let mut host = machine.start();
    host.poll();
    machine.work(&mut host, SignedDuration::from_hours(2));
    host.refresh();
    work_refreshing(&machine, &mut host, 4);
    let stored = stored_today(&machine);
    assert!(!host.refresh_failed());

    machine.clock.advance(SignedDuration::from_secs(-60));
    host.refresh();

    assert!(host.refresh_failed());
    assert_eq!(stored_today(&machine), stored);
}

/// The size of the database and the time of an export and an import on a long history, see
/// docs/perf/database-size.md. Run with `cargo test --release -p bientot-app --lib
/// measure_database_size_on_a_long_history -- --ignored --nocapture --test-threads=1`.
#[test]
#[ignore = "a measurement, not a check"]
fn measure_database_size_on_a_long_history() {
    const RUNS: usize = 5;
    for weeks in [1, 26, 104] {
        let machine = Machine::new();
        let mut host = machine.start();
        host.poll();
        work_weeks(&machine, &mut host, weeks);
        machine
            .connection
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .unwrap();
        let file = std::fs::metadata(machine.directory().database_file())
            .unwrap()
            .len();
        println!("{weeks} weeks: database file {file} bytes");
        let mut tables = machine
            .connection
            .prepare("SELECT name, SUM(pgsize), SUM(ncell) FROM dbstat GROUP BY name ORDER BY 2 DESC LIMIT 6;")
            .unwrap();
        for table in tables
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                ))
            })
            .unwrap()
        {
            let (name, bytes, cells) = table.unwrap();
            println!("  {name}: {bytes} bytes, {cells} cells");
        }

        let exported = machine.folder.path().join("export.bientot");
        let median = |mut times: Vec<std::time::Duration>| {
            times.sort();
            times[RUNS / 2]
        };
        let export = median(
            (0..RUNS)
                .map(|_| {
                    let _ = std::fs::remove_file(&exported);
                    let started = std::time::Instant::now();
                    bientot_store::transfer::export(
                        &machine.directory(),
                        &exported,
                        machine.clock.now(),
                    )
                    .unwrap();
                    started.elapsed()
                })
                .collect(),
        );
        let inspect = median(
            (0..RUNS)
                .map(|_| {
                    let started = std::time::Instant::now();
                    bientot_store::transfer::inspect(&exported).unwrap();
                    started.elapsed()
                })
                .collect(),
        );
        // The import a restart applies, on a PC where Bientôt never ran.
        let import = median(
            (0..RUNS)
                .map(|_| {
                    let other = tempfile::tempdir().unwrap();
                    let directory = DataDirectory::from(other.path().to_owned());
                    let started = std::time::Instant::now();
                    bientot_store::transfer::stage(&exported, &directory).unwrap();
                    bientot_store::transfer::apply_staged(
                        &directory,
                        machine.clock.now(),
                        &TimeZone::UTC,
                    )
                    .unwrap()
                    .expect("the import was staged");
                    started.elapsed()
                })
                .collect(),
        );
        println!(
            "  export {export:.2?} ({} bytes), inspect {inspect:.2?}, import {import:.2?}",
            std::fs::metadata(&exported).unwrap().len()
        );
    }
}

/// A start of the app on a long history, from opening the database to the first refresh, see
/// docs/perf/startup.md. Run with `cargo test --release -p bientot-app --lib
/// measure_start_on_a_long_history -- --ignored --nocapture --test-threads=1`.
#[test]
#[ignore = "a measurement, not a check"]
fn measure_start_on_a_long_history() {
    const RUNS: usize = 7;
    println!("| Weeks of history | Open the database | Start the day | First refresh | Total |");
    println!("| --- | --- | --- | --- | --- |");
    for weeks in [1, 26, 104] {
        let machine = Machine::new();
        {
            let mut host = machine.start();
            host.poll();
            work_weeks(&machine, &mut host, weeks);
            // Wednesday of the next week, two hours into the day.
            work_day(&machine, &mut host);
            work_day(&machine, &mut host);
            machine.work(&mut host, SignedDuration::from_hours(2));
            host.refresh();
        }
        let directory = machine.directory();
        let mut runs: Vec<[std::time::Duration; 4]> = (0..RUNS)
            .map(|_| {
                let started = std::time::Instant::now();
                let connection = bientot_store::database::open(&directory.database_file()).unwrap();
                let opened = started.elapsed();
                let loaded = load_settings(&directory).unwrap();
                let mut host = LiveHost::start(
                    &directory,
                    loaded,
                    &connection,
                    &machine.clock,
                    &machine.zones,
                    &Typing,
                )
                .unwrap();
                let host_started = started.elapsed();
                host.poll();
                host.refresh();
                let total = started.elapsed();
                [opened, host_started - opened, total - host_started, total]
            })
            .collect();
        runs.sort_by_key(|run| run[3]);
        let [opened, day, refresh, total] = runs[RUNS / 2];
        println!(
            "| {weeks} | {opened:.2?} | {day:.2?} | {refresh:.2?} | {total:.2?} ({:.2?} to {:.2?}) |",
            runs[0][3],
            runs[RUNS - 1][3]
        );
    }
}

/// The system clock, moved by whole seconds onto a weekday morning: its readings keep the
/// fraction of a second the system gives, as the app's clock does.
struct ShiftedSystemClock(std::cell::Cell<SignedDuration>);

impl ShiftedSystemClock {
    fn at(instant: Timestamp) -> Self {
        let now = SystemClock.now();
        let offset = instant.duration_since(now)
            + SignedDuration::from_nanos(i64::from(now.subsec_nanosecond()));
        Self(std::cell::Cell::new(offset))
    }

    fn advance(&self, by: SignedDuration) {
        self.0.set(self.0.get() + by);
    }
}

impl Clock for ShiftedSystemClock {
    fn now(&self) -> Timestamp {
        SystemClock.now() + self.0.get()
    }
}

/// The last input a millisecond reading reports, as Linux and Windows give it.
struct LastInput<'c> {
    clock: &'c dyn Clock,
    boot: Timestamp,
    at: std::cell::Cell<Timestamp>,
}

impl LastInputProbe for LastInput<'_> {
    fn read(&self) -> Option<bientot_domain::sources::LastInputReading> {
        let milliseconds =
            |instant: Timestamp| instant.duration_since(self.boot).as_millis() as u64;
        Some(bientot_platform::activity::reading_from_ticks(
            milliseconds(self.clock.now()),
            milliseconds(self.at.get()) as u32,
        ))
    }
}

/// Idle past the threshold from the start, then back at the keyboard: the summary of the day is
/// stored with its away time and its work, at the fractions of a second the system clock reads
/// (#388).
#[test]
fn a_return_after_idle_time_is_stored_at_the_system_clock_s_precision() {
    let machine = Machine::new();
    let clock = ShiftedSystemClock::at("2026-10-08T09:30:00Z".parse().unwrap());
    let input = LastInput {
        clock: &clock,
        boot: clock.now() - SignedDuration::from_hours(1),
        at: std::cell::Cell::new(clock.now() - SignedDuration::from_secs(10)),
    };
    let directory = machine.directory();
    let loaded = load_settings(&directory).unwrap();
    let mut host = LiveHost::start(
        &directory,
        loaded,
        &machine.connection,
        &clock,
        &machine.zones,
        &input,
    )
    .unwrap();
    let sample_for = |host: &mut LiveHost, duration: SignedDuration, typing: bool| {
        for _ in 0..duration.as_secs() / 5 {
            clock.advance(SignedDuration::from_secs(5));
            if typing {
                input.at.set(clock.now());
            }
            host.poll();
        }
    };
    host.poll();
    host.refresh();
    sample_for(&mut host, SignedDuration::from_mins(5), false);
    host.refresh();
    sample_for(&mut host, SignedDuration::from_mins(1), true);
    host.refresh();

    assert!(!host.refresh_failed(), "{}", machine.log());
    assert_eq!(machine.log(), "");
    let stored = DailySummaryRepository::new(&machine.connection)
        .read_latest(jiff::civil::date(2026, 10, 8))
        .unwrap()
        .unwrap();
    let labels: Vec<_> = stored
        .snapshot()
        .breakdown()
        .entries()
        .iter()
        .map(|entry| entry.label())
        .collect();
    assert!(labels.contains(&AccountingLabel::Afk), "{labels:?}");
    assert!(labels.contains(&AccountingLabel::ActiveWork), "{labels:?}");
}
