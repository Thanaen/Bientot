//! The running boot from this kernel's files and clocks.

use std::io::ErrorKind;
use std::time::Duration;

use bientot_platform::power_history::HistoryUnavailable;
use rustix::time::{ClockId, clock_gettime};

use super::{BootReading, boot_id, boot_time};

pub fn read() -> Result<BootReading, HistoryUnavailable> {
    let booted_at = boot_time(&file("/proc/stat")?).ok_or(HistoryUnavailable::Malformed)?;
    let boot_id =
        boot_id(&file("/proc/sys/kernel/random/boot_id")?).ok_or(HistoryUnavailable::Malformed)?;
    // Read together, so that the difference holds the sleep and not the time between the reads.
    let monotonic = clock(ClockId::Monotonic);
    let boottime = clock(ClockId::Boottime);
    Ok(BootReading {
        boot_id,
        booted_at,
        asleep: boottime.saturating_sub(monotonic),
    })
}

fn file(path: &str) -> Result<String, HistoryUnavailable> {
    std::fs::read_to_string(path).map_err(|error| match error.kind() {
        ErrorKind::NotFound => HistoryUnavailable::NoSource,
        ErrorKind::PermissionDenied => HistoryUnavailable::AccessDenied,
        kind => HistoryUnavailable::Failed(kind.to_string()),
    })
}

fn clock(id: ClockId) -> Duration {
    let now = clock_gettime(id);
    Duration::new(now.tv_sec as u64, now.tv_nsec as u32)
}
