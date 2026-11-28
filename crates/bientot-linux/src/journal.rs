//! The power history Linux keeps for Bientôt's start (`contracts/linux-backends.md`,
//! `PowerBoundaryLog`). Until the journal reader (T092), the fallback: the boot of this system,
//! from `/proc/stat`, and whether it slept since, from the two clocks that disagree by the time
//! asleep.

use std::time::Duration;

use bientot_platform::power_history::{
    HistoryUnavailable, PowerBoundaries, PowerBoundary, PowerBoundaryKind, PowerBoundaryLog,
};
use jiff::Timestamp;

#[cfg(target_os = "linux")]
mod native;
#[cfg(test)]
mod tests;

/// The ledger origin of what [`BootTimeLog`] records.
pub const BOOT_TIME_ORIGIN: &str = "linux-boot-time";

/// More than this between `CLOCK_BOOTTIME` and `CLOCK_MONOTONIC` means the system slept since it
/// booted, at instants this log cannot know. Less is the clocks' own drift.
pub const SLEEP_THRESHOLD: Duration = Duration::from_secs(5);

/// What the kernel tells of the running boot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BootReading {
    /// `/proc/sys/kernel/random/boot_id`, which names this boot alone.
    pub boot_id: String,
    /// `btime` of `/proc/stat`.
    pub booted_at: Timestamp,
    /// `CLOCK_BOOTTIME` minus `CLOCK_MONOTONIC`: the time spent asleep since the boot.
    pub asleep: Duration,
}

/// The boot of `reading` when it is at or after `since`, keyed by the boot id so that a read
/// after the wall clock moved names the same boot. Not complete when the system slept since: a
/// suspend and its resume are missing from it.
pub fn boot_boundaries(
    reading: &BootReading,
    since: Timestamp,
    record_limit: usize,
) -> PowerBoundaries {
    let boundaries: Vec<_> = (reading.booted_at >= since)
        .then(|| PowerBoundary {
            kind: PowerBoundaryKind::Boot,
            at: reading.booted_at,
            source_key: format!("boot:{}", reading.boot_id),
        })
        .into_iter()
        .collect();
    PowerBoundaries {
        complete: reading.asleep <= SLEEP_THRESHOLD && boundaries.len() <= record_limit,
        boundaries: boundaries.into_iter().take(record_limit).collect(),
    }
}

/// `btime` of `/proc/stat`, in seconds since the epoch.
pub fn boot_time(proc_stat: &str) -> Option<Timestamp> {
    let seconds = proc_stat
        .lines()
        .find_map(|line| line.strip_prefix("btime "))?
        .trim()
        .parse()
        .ok()?;
    Timestamp::from_second(seconds).ok()
}

/// The boot id as the kernel writes it, a UUID and a line feed.
pub fn boot_id(text: &str) -> Option<String> {
    let id = text.trim();
    (!id.is_empty() && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')).then(|| id.into())
}

/// The boot of this system as a [`PowerBoundaryLog`], read again at each [`read`].
///
/// [`read`]: PowerBoundaryLog::read
pub struct BootTimeLog<R> {
    read: R,
}

impl<R: Fn() -> Result<BootReading, HistoryUnavailable>> BootTimeLog<R> {
    pub fn new(read: R) -> Self {
        Self { read }
    }
}

#[cfg(target_os = "linux")]
impl BootTimeLog<fn() -> Result<BootReading, HistoryUnavailable>> {
    /// The kernel of this process.
    pub fn of_this_system() -> Self {
        Self::new(native::read)
    }
}

impl<R: Fn() -> Result<BootReading, HistoryUnavailable>> PowerBoundaryLog for BootTimeLog<R> {
    fn origin(&self) -> &'static str {
        BOOT_TIME_ORIGIN
    }

    fn read(
        &self,
        since: Timestamp,
        record_limit: usize,
    ) -> Result<PowerBoundaries, HistoryUnavailable> {
        Ok(boot_boundaries(&(self.read)()?, since, record_limit))
    }
}
