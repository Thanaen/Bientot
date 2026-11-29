use std::time::Duration;

use bientot_domain::intervals::UtcInterval;
use bientot_platform::power_history::{
    HistoryNames, HistoryUnavailable, PowerBoundaries, PowerBoundary, PowerBoundaryKind,
    PowerBoundaryLog, PowerHistoryIntervalKind, PowerHistoryRead, PowerHistoryReader, RECORD_LIMIT,
};
use jiff::Timestamp;

use super::{
    BOOT_TIME_ORIGIN, BootReading, BootTimeLog, JOURNAL_ORIGIN, JournalLog, JournalOrBootTime,
    JournalOutput, boot_id, boot_time, journal_boundaries, journalctl_refusal,
};

const PROC_STAT: &str = "cpu  2255 34 2290 22625563 6290 127 456 0 0 0
cpu0 1132 34 1441 11311718 3675 127 438 0 0 0
intr 114930548 113199788 3 0 5 263 0 4 [...]
ctxt 1990473
btime 1795850400
processes 2915
procs_running 1
procs_blocked 0
";

const BOOT_ID: &str = "4d3c2b1a-8f7e-4a6b-9c0d-1e2f3a4b5c6d";

fn reading(asleep: Duration) -> BootReading {
    BootReading {
        boot_id: BOOT_ID.into(),
        booted_at: "2026-11-28T07:20:00Z".parse().unwrap(),
        asleep,
    }
}

fn log(asleep: Duration) -> BootTimeLog<impl Fn() -> Result<BootReading, HistoryUnavailable>> {
    BootTimeLog::new(move || Ok(reading(asleep)))
}

fn boot() -> PowerBoundary {
    PowerBoundary {
        kind: PowerBoundaryKind::Boot,
        at: "2026-11-28T07:20:00Z".parse().unwrap(),
        source_key: format!("boot:{BOOT_ID}"),
    }
}

#[test]
fn reads_the_boot_time_of_proc_stat() {
    assert_eq!(
        boot_time(PROC_STAT),
        Some("2026-11-28T07:20:00Z".parse().unwrap())
    );
    assert_eq!(boot_time("cpu  1 2 3\nbtime x\n"), None);
    assert_eq!(boot_time("cpu  1 2 3\n"), None);
}

#[test]
fn reads_the_boot_id_without_its_line_feed() {
    assert_eq!(boot_id(&format!("{BOOT_ID}\n")), Some(BOOT_ID.into()));
    assert_eq!(boot_id("\n"), None);
    assert_eq!(boot_id("not a uuid\n"), None);
}

#[test]
fn a_boot_without_sleep_is_the_whole_history_since_it() {
    let log = log(Duration::from_millis(30));
    assert_eq!(log.origin(), "linux-boot-time");
    assert!(log.misses_sleep());
    assert_eq!(BOOT_TIME_ORIGIN, "linux-boot-time");
    assert_eq!(
        log.read(Timestamp::MIN, 4096),
        Ok(PowerBoundaries {
            boundaries: vec![boot()],
            complete: true,
        })
    );
}

#[test]
fn a_reason_names_the_boot_time() {
    assert_eq!(
        HistoryNames::of_power(&log(Duration::ZERO)),
        HistoryNames {
            log: "linux-boot-time",
            history: "linux-boot-time",
        }
    );
}

#[test]
fn up_to_five_seconds_between_the_clocks_is_drift_and_more_is_a_sleep_it_cannot_place() {
    assert!(
        log(Duration::from_secs(5))
            .read(Timestamp::MIN, 4096)
            .unwrap()
            .complete
    );
    assert_eq!(
        log(Duration::from_millis(5001)).read(Timestamp::MIN, 4096),
        Err(HistoryUnavailable::SleptSince(
            "2026-11-28T07:20:00Z".parse().unwrap()
        ))
    );
}

#[test]
fn a_boot_before_since_is_left_out() {
    let since = "2026-11-28T07:20:01Z".parse().unwrap();
    assert_eq!(
        log(Duration::ZERO).read(since, 4096),
        Ok(PowerBoundaries {
            boundaries: Vec::new(),
            complete: true,
        })
    );
    let at_boot = "2026-11-28T07:20:00Z".parse().unwrap();
    assert_eq!(
        log(Duration::ZERO).read(at_boot, 4096).unwrap().boundaries,
        vec![boot()]
    );
}

#[test]
fn a_limit_of_no_record_reads_as_incomplete() {
    assert_eq!(
        log(Duration::ZERO).read(Timestamp::MIN, 0),
        Ok(PowerBoundaries {
            boundaries: Vec::new(),
            complete: false,
        })
    );
}

#[test]
fn a_kernel_it_cannot_read_is_passed_on() {
    let log = BootTimeLog::new(|| Err(HistoryUnavailable::NoSource));
    assert_eq!(
        log.read(Timestamp::MIN, 4096),
        Err(HistoryUnavailable::NoSource)
    );
}

#[cfg(target_os = "linux")]
#[test]
fn this_kernel_names_a_boot_before_now() {
    let boundaries = BootTimeLog::of_this_system()
        .read(Timestamp::MIN, 4096)
        .unwrap()
        .boundaries;
    let [boot] = boundaries.as_slice() else {
        panic!("one boot: {boundaries:?}");
    };
    assert_eq!(boot.kind, PowerBoundaryKind::Boot);
    assert!(boot.at < Timestamp::now());
    assert!(boot.source_key.starts_with("boot:"));
}

/// `journalctl --system --list-boots --output=json` as systemd 255 prints it, for a boot on the
/// 27th and the running one.
const BOOTS: &str = r#"[{"index":-1,"boot_id":"0f1e2d3c4b5a69788796a5b4c3d2e1f0","first_entry":1795764600000000,"last_entry":1795801500000000},{"index":0,"boot_id":"4d3c2b1a8f7e4a6b9c0d1e2f3a4b5c6d","first_entry":1795850400000000,"last_entry":1795872060000000}]"#;

/// The sleep entries as journald 255 writes them with `--output-fields=MESSAGE_ID`, fields in its
/// varying order: a suspend at 12:05:00.25 and its resume at 13:20:00.5 on the 28th.
const SLEEPS: &str = r#"{"__REALTIME_TIMESTAMP":"1795867500250000","__SEQNUM_ID":"5bb1dafe58a4437aac8a291ffe3f71c0","__MONOTONIC_TIMESTAMP":"17100250000","MESSAGE_ID":"6bbd95ee977941e497c48be27c254128","__SEQNUM":"379","_BOOT_ID":"4d3c2b1a8f7e4a6b9c0d1e2f3a4b5c6d","__CURSOR":"s=5bb1dafe58a4437aac8a291ffe3f71c0;i=17b;b=4d3c2b1a8f7e4a6b9c0d1e2f3a4b5c6d;m=3fb466c90;t=661622b5c6a10;x=84d8ed072deeb190"}
{"__SEQNUM_ID":"5bb1dafe58a4437aac8a291ffe3f71c0","MESSAGE_ID":"8811e6df2a8e40f58a94cea26f8ebf14","__MONOTONIC_TIMESTAMP":"17105500000","__SEQNUM":"380","__CURSOR":"s=5bb1dafe58a4437aac8a291ffe3f71c0;i=17c;b=4d3c2b1a8f7e4a6b9c0d1e2f3a4b5c6d;m=3fb966160;t=661623d9b9c20;x=8034881bcb705e91","__REALTIME_TIMESTAMP":"1795872000500000","_BOOT_ID":"4d3c2b1a8f7e4a6b9c0d1e2f3a4b5c6d"}
"#;

/// What `journalctl` writes on standard error when this user may open no journal file.
const NO_PERMISSION: &str = "No journal files were opened due to insufficient permissions.\n";

fn journal(boots: &str, sleeps: &str) -> JournalOutput {
    JournalOutput {
        boots: boots.into(),
        sleeps: sleeps.into(),
    }
}

fn boundary(kind: PowerBoundaryKind, at: &str, source_key: &str) -> PowerBoundary {
    PowerBoundary {
        kind,
        at: at.parse().unwrap(),
        source_key: source_key.into(),
    }
}

fn journal_log(
    output: JournalOutput,
) -> JournalLog<impl Fn(usize) -> Result<JournalOutput, HistoryUnavailable>> {
    JournalLog::new(move |_| Ok(output.clone()))
}

#[test]
fn reads_each_boot_the_shutdown_before_it_and_each_sleep() {
    let log = journal_log(journal(BOOTS, SLEEPS));
    assert_eq!(log.origin(), "linux-power-history");
    assert_eq!(JOURNAL_ORIGIN, "linux-power-history");
    assert_eq!(
        log.read(Timestamp::MIN, RECORD_LIMIT),
        Ok(PowerBoundaries {
            boundaries: vec![
                boundary(
                    PowerBoundaryKind::Boot,
                    "2026-11-27T07:30:00Z",
                    "journal-boot:0f1e2d3c4b5a69788796a5b4c3d2e1f0",
                ),
                boundary(
                    PowerBoundaryKind::Shutdown,
                    "2026-11-27T17:45:00Z",
                    "journal-shutdown:0f1e2d3c4b5a69788796a5b4c3d2e1f0",
                ),
                boundary(
                    PowerBoundaryKind::Boot,
                    "2026-11-28T07:20:00Z",
                    "journal-boot:4d3c2b1a8f7e4a6b9c0d1e2f3a4b5c6d",
                ),
                boundary(
                    PowerBoundaryKind::Suspend,
                    "2026-11-28T12:05:00.25Z",
                    "journal:4d3c2b1a8f7e4a6b9c0d1e2f3a4b5c6d:17100250000",
                ),
                boundary(
                    PowerBoundaryKind::Resume,
                    "2026-11-28T13:20:00.5Z",
                    "journal:4d3c2b1a8f7e4a6b9c0d1e2f3a4b5c6d:17105500000",
                ),
            ],
            complete: true,
        })
    );
}

#[test]
fn the_reader_finds_the_night_off_and_the_lunch_asleep() {
    let reader = PowerHistoryReader::new(journal_log(journal(BOOTS, SLEEPS)), RECORD_LIMIT);
    let window = UtcInterval::new(
        "2026-11-27T00:00:00Z".parse().unwrap(),
        "2026-11-29T00:00:00Z".parse().unwrap(),
    )
    .unwrap();
    let PowerHistoryRead::Complete(history) = reader.read(window) else {
        panic!("a complete history");
    };
    let intervals: Vec<_> = history
        .intervals
        .iter()
        .map(|interval| {
            (
                interval.kind(),
                interval.start().at.to_string(),
                interval.end().at.to_string(),
            )
        })
        .collect();
    assert_eq!(
        intervals,
        [
            (
                PowerHistoryIntervalKind::PoweredOff,
                "2026-11-27T17:45:00Z".to_owned(),
                "2026-11-28T07:20:00Z".to_owned(),
            ),
            (
                PowerHistoryIntervalKind::Suspended,
                "2026-11-28T12:05:00.25Z".to_owned(),
                "2026-11-28T13:20:00.5Z".to_owned(),
            ),
        ]
    );
    assert_eq!(history.boots.len(), 2);
}

#[test]
fn boundaries_before_since_are_left_out() {
    let since = "2026-11-28T07:20:00Z".parse().unwrap();
    let kinds: Vec<_> = journal_boundaries(&journal(BOOTS, SLEEPS), since, RECORD_LIMIT)
        .unwrap()
        .boundaries
        .into_iter()
        .map(|boundary| boundary.kind)
        .collect();
    assert_eq!(
        kinds,
        [
            PowerBoundaryKind::Boot,
            PowerBoundaryKind::Suspend,
            PowerBoundaryKind::Resume,
        ]
    );
}

#[test]
fn more_than_the_limit_reads_as_incomplete() {
    assert!(
        journal_boundaries(&journal(BOOTS, SLEEPS), Timestamp::MIN, 5)
            .unwrap()
            .complete
    );
    assert!(
        !journal_boundaries(&journal(BOOTS, SLEEPS), Timestamp::MIN, 4)
            .unwrap()
            .complete
    );
    assert!(
        !journal_boundaries(&journal(BOOTS, ""), Timestamp::MIN, 0)
            .unwrap()
            .complete
    );
}

#[test]
fn a_journal_without_sleep_and_its_notice_lines_read_as_its_boots() {
    let boundaries = journal_boundaries(
        &journal(BOOTS, "-- No entries --\n"),
        Timestamp::MIN,
        RECORD_LIMIT,
    )
    .unwrap();
    assert_eq!(boundaries.boundaries.len(), 3);
    assert!(boundaries.complete);
}

#[test]
fn no_boot_or_a_boot_list_that_is_not_json_is_no_journal() {
    for boots in [
        "",
        "[]",
        // An older systemd prints the table whatever the output.
        " -1 0f1e2d3c4b5a69788796a5b4c3d2e1f0 Fri 2026-11-27 07:30:00 UTC\u{2014}Fri 2026-11-27 17:45:00 UTC\n",
    ] {
        assert_eq!(
            journal_boundaries(&journal(boots, SLEEPS), Timestamp::MIN, RECORD_LIMIT),
            Err(HistoryUnavailable::NoSource),
            "{boots:?}"
        );
    }
}

#[test]
fn an_entry_or_a_boot_it_cannot_decode_is_malformed() {
    let unknown_message = SLEEPS.replace(
        "6bbd95ee977941e497c48be27c254128",
        "98268866d1d54a499c4e98921d93bc40",
    );
    let no_instant = SLEEPS.replace("\"__REALTIME_TIMESTAMP\":\"1795867500250000\",", "");
    let no_boot = BOOTS.replace("\"boot_id\":\"0f1e2d3c4b5a69788796a5b4c3d2e1f0\",", "");
    for (boots, sleeps) in [
        (BOOTS, unknown_message.as_str()),
        (BOOTS, no_instant.as_str()),
        (BOOTS, "{\"MESSAGE_ID\":"),
        (no_boot.as_str(), SLEEPS),
        ("[{\"boot_id\":", SLEEPS),
    ] {
        assert_eq!(
            journal_boundaries(&journal(boots, sleeps), Timestamp::MIN, RECORD_LIMIT),
            Err(HistoryUnavailable::Malformed),
            "{boots:?} {sleeps:?}"
        );
    }
}

#[test]
fn a_journal_this_user_may_not_read_is_denied_and_another_failure_says_what_failed() {
    assert_eq!(
        journalctl_refusal(NO_PERMISSION, false),
        Some(HistoryUnavailable::AccessDenied)
    );
    let hint = "Hint: You are currently not seeing messages from other users and the system.\n";
    assert_eq!(
        journalctl_refusal(hint, true),
        Some(HistoryUnavailable::AccessDenied)
    );
    assert_eq!(
        journalctl_refusal("\nFailed to seek: Bad message\nmore\n", false),
        Some(HistoryUnavailable::Failed(
            "Failed to seek: Bad message".into()
        ))
    );
    assert_eq!(
        journalctl_refusal("", false),
        Some(HistoryUnavailable::Failed("journalctl failed".into()))
    );
    assert_eq!(journalctl_refusal("", true), None);
}

#[test]
fn the_boot_time_answers_where_the_journal_cannot_be_read() {
    for refusal in [
        HistoryUnavailable::AccessDenied,
        HistoryUnavailable::NoSource,
    ] {
        let log = JournalOrBootTime {
            journal: JournalLog::new(move |_| Err(refusal.clone())),
            boot_time: log(Duration::ZERO),
        };
        assert_eq!(
            log.read(Timestamp::MIN, RECORD_LIMIT),
            Ok(PowerBoundaries {
                boundaries: vec![boot()],
                complete: true,
            })
        );
    }
}

#[test]
fn a_journal_that_answers_or_fails_otherwise_is_not_replaced() {
    let readable = JournalOrBootTime {
        journal: journal_log(journal(BOOTS, SLEEPS)),
        boot_time: log(Duration::ZERO),
    };
    assert_eq!(
        readable
            .read(Timestamp::MIN, RECORD_LIMIT)
            .unwrap()
            .boundaries
            .len(),
        5
    );
    for failure in [
        HistoryUnavailable::Malformed,
        HistoryUnavailable::Failed("journalctl did not answer in time".into()),
    ] {
        let log = JournalOrBootTime {
            journal: JournalLog::new({
                let failure = failure.clone();
                move |_| Err(failure.clone())
            }),
            boot_time: log(Duration::ZERO),
        };
        assert_eq!(log.read(Timestamp::MIN, RECORD_LIMIT), Err(failure));
    }
    assert_eq!(
        HistoryNames::of_power(&readable),
        HistoryNames {
            log: "linux-power-history",
            history: "linux-power-history",
        }
    );
    // The journal tells every sleep; the boot time it falls back to does not.
    assert!(!readable.journal.misses_sleep());
    assert!(readable.misses_sleep());
}

/// The journal of the machine that runs the tests, when it has one this user may read.
#[cfg(target_os = "linux")]
#[test]
fn this_systems_journal_reads_or_says_why_not() {
    match JournalLog::of_this_system().read(Timestamp::MIN, RECORD_LIMIT) {
        Ok(boundaries) => {
            assert!(
                boundaries
                    .boundaries
                    .iter()
                    .any(|boundary| boundary.kind == PowerBoundaryKind::Boot),
                "{boundaries:?}"
            );
        }
        Err(HistoryUnavailable::AccessDenied | HistoryUnavailable::NoSource) => {}
        Err(failure) => panic!("{failure:?}"),
    }
}
