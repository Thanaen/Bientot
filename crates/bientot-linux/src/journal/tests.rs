use std::time::Duration;

use bientot_platform::power_history::{
    HistoryNames, HistoryUnavailable, PowerBoundaries, PowerBoundary, PowerBoundaryKind,
    PowerBoundaryLog,
};
use jiff::Timestamp;

use super::{BOOT_TIME_ORIGIN, BootReading, BootTimeLog, boot_id, boot_time};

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
        Ok(PowerBoundaries {
            boundaries: vec![boot()],
            complete: false,
        })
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
