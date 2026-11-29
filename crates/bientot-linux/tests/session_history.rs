//! The first start on Linux (spec US7, scenarios 3 and 4; D-026): the session logind says opened
//! this morning counts provisionally from its opening to Bientôt's start, outside lunch and the
//! sleep the power history knows, behind one review per run; an opening logind does not know
//! rebuilds nothing. The power history is read as the app reads it, from the journal, from the
//! boot time where the journal cannot be read, or from the boot time alone in a Flatpak.

use std::time::Duration;

use bientot_domain::accounting::{
    AccountingInput, AccountingLabel, AccountingPolicy, AccountingResult, ActivityCoverage,
    ActivitySegment, ActivityState, AutomaticOrigin, LongLockReviewReason, OperationKey,
    SessionState, WorkdayTransition, WorkdayTransitionKind, calculate,
};
use bientot_domain::intervals::UtcInterval;
use bientot_domain::time::{FrozenClock, LocalWorkday, WorkdayWindow};
use bientot_linux::journal::{
    BootReading, BootTimeLog, JournalLog, JournalOrBootTime, JournalOutput,
};
use bientot_linux::session_history::{LogindSessionLog, SessionOpening};
use bientot_platform::power_history::{
    HistoryNames, HistoryUnavailable, PowerBoundaryLog, PowerHistoryReader, PowerHistoryRecovery,
};
use bientot_platform::session_history::{self, SessionHistoryReader, SessionHistoryRecovery};
use bientot_store::sessions::SessionEventRepository;
use jiff::{SignedDuration, Timestamp};
use rusqlite::Connection;
use tempfile::TempDir;

const BOOT_ID: &str = "4d3c2b1a8f7e4a6b9c0d1e2f3a4b5c6d";

/// Monday 30 November 2026 at `hour`:`minute` UTC.
fn at(hour: i64, minute: i64) -> Timestamp {
    "2026-11-30T00:00:00Z".parse::<Timestamp>().unwrap()
        + SignedDuration::from_hours(hour)
        + SignedDuration::from_mins(minute)
}

fn microseconds(instant: Timestamp) -> i64 {
    instant.as_microsecond()
}

fn interval(start: (i64, i64), end: (i64, i64)) -> UtcInterval {
    UtcInterval::new(at(start.0, start.1), at(end.0, end.1)).unwrap()
}

fn window() -> WorkdayWindow {
    WorkdayWindow {
        workday: LocalWorkday::new(jiff::civil::date(2026, 11, 30), "UTC"),
        start: at(0, 0),
        end: at(24, 0),
    }
}

/// Bientôt's first start.
fn installed() -> Timestamp {
    at(14, 5)
}

/// Last week's boot, ended on Friday evening, and this morning's from 7:50, as the journal lists
/// them; and a suspend from 10:00 to 10:30 this morning.
fn journal() -> JournalOutput {
    let boots = format!(
        r#"[{{"index":-1,"boot_id":"0f1e2d3c4b5a69788796a5b4c3d2e1f0","first_entry":{},"last_entry":{}}},{{"index":0,"boot_id":"{BOOT_ID}","first_entry":{},"last_entry":{}}}]"#,
        microseconds(at(-72, 0) + SignedDuration::from_hours(8)),
        microseconds(at(-72, 0) + SignedDuration::from_hours(18)),
        microseconds(at(7, 50)),
        microseconds(at(14, 4)),
    );
    let entry = |message_id: &str, instant: Timestamp, monotonic: i64| {
        format!(
            r#"{{"__REALTIME_TIMESTAMP":"{}","__MONOTONIC_TIMESTAMP":"{monotonic}","MESSAGE_ID":"{message_id}","_BOOT_ID":"{BOOT_ID}"}}"#,
            microseconds(instant)
        )
    };
    let sleeps = [
        entry(
            bientot_linux::journal::SLEEP_START,
            at(10, 0),
            7_800_000_000,
        ),
        entry(
            bientot_linux::journal::SLEEP_STOP,
            at(10, 30),
            7_805_000_000,
        ),
    ]
    .join("\n");
    JournalOutput { boots, sleeps }
}

fn boot_time(
    asleep: Duration,
) -> BootTimeLog<impl Fn() -> Result<BootReading, HistoryUnavailable>> {
    BootTimeLog::new(move || {
        Ok(BootReading {
            boot_id: BOOT_ID.to_owned(),
            booted_at: at(7, 50),
            asleep,
        })
    })
}

/// The session logind says opened at 8:32, or at the instant it does not know.
fn logind(
    timestamp_us: u64,
) -> LogindSessionLog<impl Fn() -> Result<SessionOpening, HistoryUnavailable>> {
    LogindSessionLog::new(move || {
        Ok(SessionOpening {
            id: "2".to_owned(),
            timestamp_us,
        })
    })
}

fn opened_at_half_past_eight() -> u64 {
    u64::try_from(microseconds(at(8, 32))).unwrap()
}

struct Database {
    _directory: TempDir,
    connection: Connection,
}

impl Database {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let connection =
            bientot_store::database::open(&directory.path().join("worktime.db")).unwrap();
        bientot_store::database::migrate(&connection).unwrap();
        Self {
            _directory: directory,
            connection,
        }
    }
}

/// The first start as the app runs it: the power history, then the session history, then the
/// session Bientôt finds unlocked. Returns the session history's reason, if any.
fn first_start(
    database: &Database,
    clock: &FrozenClock,
    power: impl PowerBoundaryLog + Send + 'static,
    session: LogindSessionLog<
        impl Fn() -> Result<SessionOpening, HistoryUnavailable> + Send + 'static,
    >,
) -> Option<String> {
    let events = || SessionEventRepository::new(&database.connection, clock);
    PowerHistoryRecovery::new(events(), PowerHistoryRecovery::READ_TIMEOUT)
        .recover(&window(), move |window| {
            PowerHistoryReader::new(power, bientot_platform::power_history::RECORD_LIMIT)
                .read(window)
        })
        .unwrap();
    let names = HistoryNames::of_session(&session);
    let history = SessionHistoryRecovery::new(events(), SessionHistoryRecovery::READ_TIMEOUT)
        .recover(&window(), installed(), move |window| {
            SessionHistoryReader::new(session, session_history::RECORD_LIMIT).read(window)
        });
    events()
        .record(
            OperationKey::new("lifecycle:startup").unwrap(),
            WorkdayTransition::new(
                installed(),
                "UTC",
                WorkdayTransitionKind::SessionObserved(SessionState::Unlocked),
            )
            .unwrap(),
        )
        .unwrap();
    history.reason(names)
}

/// The day at 15:05, the activity watched from 14:05, lunch from 12:00 to 13:00.
fn account(database: &Database, clock: &FrozenClock) -> AccountingResult {
    let history = SessionEventRepository::new(&database.connection, clock)
        .read_for_accounting(&window())
        .unwrap();
    calculate(
        &AccountingInput::new(
            window(),
            at(15, 5),
            AccountingPolicy::new(interval((12, 0), (13, 0)), SignedDuration::from_mins(90))
                .unwrap(),
            ActivityCoverage::new(
                interval((0, 0), (15, 5)),
                [ActivitySegment::new(
                    interval((14, 5), (15, 5)),
                    ActivityState::Active,
                    AutomaticOrigin::new("built-in").unwrap(),
                )],
            ),
            history,
            Vec::new(),
        )
        .unwrap(),
    )
    .unwrap()
}

/// The rebuilt runs, each provisional and under its own « Avant Bientôt » review.
fn rebuilt(result: &AccountingResult) -> Vec<UtcInterval> {
    let runs: Vec<_> = result
        .timeline()
        .segments()
        .iter()
        .filter(|segment| segment.label() == AccountingLabel::RebuiltWork)
        .map(|segment| segment.interval())
        .collect();
    let reviewed: Vec<_> = result
        .pending_reviews()
        .iter()
        .filter(|review| review.reason == LongLockReviewReason::RebuiltSession)
        .map(|review| review.locked_episode)
        .collect();
    assert_eq!(reviewed, runs, "one review per rebuilt run");
    runs
}

fn suspended(result: &AccountingResult) -> Vec<UtcInterval> {
    result
        .timeline()
        .segments()
        .iter()
        .filter(|segment| segment.label() == AccountingLabel::Suspended)
        .map(|segment| segment.interval())
        .collect()
}

#[test]
fn with_the_journal_the_morning_counts_from_the_opening_less_the_sleep() {
    let database = Database::new();
    let clock = FrozenClock::new(installed());
    let power = JournalOrBootTime {
        journal: JournalLog::new(|_| Ok(journal())),
        boot_time: boot_time(Duration::from_secs(30 * 60)),
    };

    let reason = first_start(
        &database,
        &clock,
        power,
        logind(opened_at_half_past_eight()),
    );
    let result = account(&database, &clock);

    assert_eq!(reason, None);
    // The night off, to this morning's boot, and the suspend.
    assert_eq!(
        suspended(&result),
        [interval((0, 0), (7, 50)), interval((10, 0), (10, 30))]
    );
    assert_eq!(
        rebuilt(&result),
        [
            interval((8, 32), (10, 0)),
            interval((10, 30), (12, 0)),
            interval((13, 0), (14, 5)),
        ]
    );
}

#[test]
fn without_the_journal_the_sleep_is_unknown_and_the_morning_counts_from_the_opening() {
    let database = Database::new();
    let clock = FrozenClock::new(installed());
    let power = JournalOrBootTime {
        journal: JournalLog::new(|_| Err(HistoryUnavailable::AccessDenied)),
        boot_time: boot_time(Duration::from_secs(30 * 60)),
    };

    let reason = first_start(
        &database,
        &clock,
        power,
        logind(opened_at_half_past_eight()),
    );
    let result = account(&database, &clock);

    assert_eq!(reason, None);
    assert_eq!(suspended(&result), []);
    assert_eq!(
        rebuilt(&result),
        [interval((8, 32), (12, 0)), interval((13, 0), (14, 5))]
    );
}

#[test]
fn in_a_flatpak_the_boot_and_the_opening_give_the_morning() {
    let database = Database::new();
    let clock = FrozenClock::new(installed());

    let reason = first_start(
        &database,
        &clock,
        boot_time(Duration::ZERO),
        logind(opened_at_half_past_eight()),
    );
    let result = account(&database, &clock);

    assert_eq!(reason, None);
    assert_eq!(
        rebuilt(&result),
        [interval((8, 32), (12, 0)), interval((13, 0), (14, 5))]
    );
}

#[test]
fn an_opening_logind_does_not_know_rebuilds_nothing() {
    let database = Database::new();
    let clock = FrozenClock::new(installed());
    let power = JournalOrBootTime {
        journal: JournalLog::new(|_| Ok(journal())),
        boot_time: boot_time(Duration::from_secs(30 * 60)),
    };

    let reason = first_start(&database, &clock, power, logind(0));
    let result = account(&database, &clock);

    assert_eq!(reason.as_deref(), Some("linux-session-history-unavailable"));
    assert_eq!(rebuilt(&result), []);
}
