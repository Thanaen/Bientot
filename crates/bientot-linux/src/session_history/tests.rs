use bientot_domain::intervals::UtcInterval;
use bientot_platform::power_history::HistoryNames;
use bientot_platform::session_history::{
    SessionHistory, SessionHistoryRead, SessionHistoryReader, SessionHistoryUnavailable,
};

use super::*;

/// Monday 26 October 2026 at 8:32:05.25 UTC, in microseconds since the epoch.
const OPENED_US: u64 = 1_793_003_525_250_000;

fn opened() -> Timestamp {
    "2026-10-26T08:32:05.25Z".parse().unwrap()
}

fn opening(timestamp_us: u64) -> SessionOpening {
    SessionOpening {
        id: "2".to_owned(),
        timestamp_us,
    }
}

fn log(
    read: Result<SessionOpening, HistoryUnavailable>,
) -> LogindSessionLog<impl Fn() -> Result<SessionOpening, HistoryUnavailable>> {
    LogindSessionLog::new(move || read.clone())
}

fn logon() -> SessionBoundary {
    SessionBoundary {
        kind: SessionBoundaryKind::Logon,
        at: opened(),
        source_key: "logind-session:2".to_owned(),
    }
}

#[test]
fn the_opening_is_one_logon_keyed_by_the_session() {
    assert_eq!(
        opening_boundaries(&opening(OPENED_US), "2026-10-26T00:00:00Z".parse().unwrap()),
        Ok(SessionBoundaries {
            boundaries: vec![logon()],
            complete: true,
        })
    );
}

#[test]
fn an_opening_before_since_gives_no_boundary() {
    assert_eq!(
        opening_boundaries(&opening(OPENED_US), "2026-10-26T08:33:00Z".parse().unwrap()),
        Ok(SessionBoundaries {
            boundaries: Vec::new(),
            complete: true,
        })
    );
}

#[test]
fn an_opening_logind_does_not_know_is_no_source() {
    assert_eq!(
        opening_boundaries(&opening(0), Timestamp::MIN),
        Err(HistoryUnavailable::NoSource)
    );
}

#[test]
fn an_opening_out_of_range_is_malformed() {
    assert_eq!(
        opening_boundaries(&opening(u64::MAX), Timestamp::MIN),
        Err(HistoryUnavailable::Malformed)
    );
}

#[test]
fn the_log_records_no_lock_and_names_the_linux_history() {
    let log = log(Ok(opening(OPENED_US)));

    assert_eq!(log.lock_history(), LockHistory::NotRecorded);
    assert_eq!(
        HistoryNames::of_session(&log),
        HistoryNames {
            log: "linux-session-history",
            history: "linux-session-history",
        }
    );
}

#[test]
fn the_reader_puts_a_morning_opening_in_the_window_and_last_nights_before_it() {
    let window = |start: &str, end: &str| {
        UtcInterval::new(start.parse().unwrap(), end.parse().unwrap()).unwrap()
    };
    let reader = SessionHistoryReader::new(log(Ok(opening(OPENED_US))), 4096);

    assert_eq!(
        reader.read(window("2026-10-26T00:00:00Z", "2026-10-26T14:05:00Z")),
        SessionHistoryRead::Complete(SessionHistory {
            before_window: None,
            in_window: vec![logon()],
        })
    );
    assert_eq!(
        reader.read(window("2026-10-27T00:00:00Z", "2026-10-27T09:00:00Z")),
        SessionHistoryRead::Complete(SessionHistory {
            before_window: Some(logon()),
            in_window: Vec::new(),
        })
    );
}

#[test]
fn no_session_or_a_refused_read_carries_no_history() {
    let window = UtcInterval::new(opened(), "2026-10-26T14:05:00Z".parse().unwrap()).unwrap();
    for read in [
        Err(HistoryUnavailable::NoSource),
        Err(HistoryUnavailable::Failed(
            "org.freedesktop.DBus.Error.AccessDenied".to_owned(),
        )),
        Ok(opening(0)),
    ] {
        assert_eq!(
            SessionHistoryReader::new(log(read), 4096).read(window),
            SessionHistoryRead::Unavailable(SessionHistoryUnavailable::LogUnavailable)
        );
    }
}

#[cfg(target_os = "linux")]
#[test]
fn this_machine_gives_its_session_opening_or_no_source() {
    use bientot_platform::system::InstallKind;

    match of_this_session(InstallKind::Portable).read(Timestamp::MIN, 4096) {
        Ok(SessionBoundaries {
            boundaries,
            complete: true,
        }) => assert!(
            matches!(boundaries.as_slice(), [boundary] if boundary.kind == SessionBoundaryKind::Logon),
            "{boundaries:?}"
        ),
        Err(HistoryUnavailable::NoSource) => {}
        read => panic!("{read:?}"),
    }
}
