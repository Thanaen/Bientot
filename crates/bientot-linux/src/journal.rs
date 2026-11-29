//! The power history Linux keeps for Bientôt's start (`contracts/linux-backends.md`,
//! `PowerBoundaryLog`): the boots and sleeps of the system journal, and when the journal cannot be
//! read here, the boot of this system, from `/proc/stat`, and whether it slept since, from the two
//! clocks that disagree by the time asleep.

use std::time::Duration;

use bientot_platform::power_history::{
    HistoryUnavailable, PowerBoundaries, PowerBoundary, PowerBoundaryKind, PowerBoundaryLog,
};
use jiff::Timestamp;
use serde_json::Value;

#[cfg(target_os = "linux")]
mod journalctl;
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
/// after the wall clock moved names the same boot. When the system slept since the boot, a
/// suspend and its resume are missing from it: the boot is then all this log can tell.
pub fn boot_boundaries(
    reading: &BootReading,
    since: Timestamp,
    record_limit: usize,
) -> Result<PowerBoundaries, HistoryUnavailable> {
    if reading.asleep > SLEEP_THRESHOLD {
        return Err(HistoryUnavailable::SleptSince(reading.booted_at));
    }
    let boundaries: Vec<_> = (reading.booted_at >= since)
        .then(|| PowerBoundary {
            kind: PowerBoundaryKind::Boot,
            at: reading.booted_at,
            source_key: format!("boot:{}", reading.boot_id),
        })
        .into_iter()
        .collect();
    Ok(PowerBoundaries {
        complete: boundaries.len() <= record_limit,
        boundaries: boundaries.into_iter().take(record_limit).collect(),
    })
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

    fn misses_sleep(&self) -> bool {
        true
    }

    fn read(
        &self,
        since: Timestamp,
        record_limit: usize,
    ) -> Result<PowerBoundaries, HistoryUnavailable> {
        boot_boundaries(&(self.read)()?, since, record_limit)
    }
}

/// The ledger origin of what [`JournalLog`] records.
pub const JOURNAL_ORIGIN: &str = "linux-power-history";

/// `SD_MESSAGE_SLEEP_START` of systemd's `sd-messages.h`, which systemd-sleep logs as the system
/// goes to sleep.
pub const SLEEP_START: &str = "6bbd95ee977941e497c48be27c254128";
/// `SD_MESSAGE_SLEEP_STOP`, which systemd-sleep logs as the system returns from sleep.
pub const SLEEP_STOP: &str = "8811e6df2a8e40f58a94cea26f8ebf14";

/// What `journalctl --system --output=json` printed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JournalOutput {
    /// `--list-boots`: one JSON array of the boots the journal holds.
    pub boots: String,
    /// The newest entries of [`SLEEP_START`] and [`SLEEP_STOP`], one JSON object a line.
    pub sleeps: String,
}

/// The boundaries `output` tells of, at or after `since`. Each boot gives a `Boot` at its first
/// entry and, but for the running one, a `Shutdown` at its last: the system wrote nothing between
/// that and the next boot. `journalctl` lists the boots oldest first, the running one last. Each
/// sleep entry gives a `Suspend` or a `Resume`, keyed by its boot and monotonic instant, which
/// name the entry whatever journal file holds it.
///
/// No boot is no journal: a journal that can be read holds the running boot. Nor is a boot list
/// that is not JSON, the table an older `journalctl` prints whatever the output; the boot time
/// stands in for both. Not complete when more than `record_limit` boundaries were read.
pub fn journal_boundaries(
    output: &JournalOutput,
    since: Timestamp,
    record_limit: usize,
) -> Result<PowerBoundaries, HistoryUnavailable> {
    let boots = journal_boots(&output.boots)?;
    let sleeps = output
        .sleeps
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("--"))
        .map(|line| sleep_boundary(line).ok_or(HistoryUnavailable::Malformed))
        .collect::<Result<Vec<_>, _>>()?;
    let mut boundaries = Vec::new();
    for (index, boot) in boots.iter().enumerate() {
        boundaries.push(PowerBoundary {
            kind: PowerBoundaryKind::Boot,
            at: boot.first,
            source_key: format!("journal-boot:{}", boot.id),
        });
        if index + 1 < boots.len() {
            boundaries.push(PowerBoundary {
                kind: PowerBoundaryKind::Shutdown,
                at: boot.last,
                source_key: format!("journal-shutdown:{}", boot.id),
            });
        }
    }
    boundaries.extend(sleeps);
    let complete = boundaries.len() <= record_limit;
    boundaries.retain(|boundary| boundary.at >= since);
    Ok(PowerBoundaries {
        boundaries,
        complete,
    })
}

/// How a `journalctl` run whose standard error is `stderr` failed, if it did. Its messages are
/// not translated.
pub fn journalctl_refusal(stderr: &str, succeeded: bool) -> Option<HistoryUnavailable> {
    const REFUSALS: [&str; 2] = [
        // No file opened: the run fails with it.
        "insufficient permissions",
        // Only this user's files opened, which hold no sleep.
        "not seeing messages from other users and the system",
    ];
    if REFUSALS.iter().any(|refusal| stderr.contains(refusal)) {
        return Some(HistoryUnavailable::AccessDenied);
    }
    (!succeeded).then(|| {
        let first_line = stderr.lines().map(str::trim).find(|line| !line.is_empty());
        HistoryUnavailable::Failed(first_line.unwrap_or("journalctl failed").to_owned())
    })
}

struct JournalBoot {
    id: String,
    first: Timestamp,
    last: Timestamp,
}

fn journal_boots(text: &str) -> Result<Vec<JournalBoot>, HistoryUnavailable> {
    let text = text.trim();
    if !text.starts_with('[') {
        return Err(HistoryUnavailable::NoSource);
    }
    let Ok(Value::Array(boots)) = serde_json::from_str(text) else {
        return Err(HistoryUnavailable::Malformed);
    };
    let boots = boots
        .iter()
        .map(|boot| {
            Some(JournalBoot {
                id: boot_id(boot.get("boot_id")?.as_str()?)?,
                first: microseconds(boot.get("first_entry")?)?,
                last: microseconds(boot.get("last_entry")?)?,
            })
        })
        .collect::<Option<Vec<_>>>()
        .ok_or(HistoryUnavailable::Malformed)?;
    if boots.is_empty() {
        return Err(HistoryUnavailable::NoSource);
    }
    Ok(boots)
}

fn sleep_boundary(line: &str) -> Option<PowerBoundary> {
    let entry: Value = serde_json::from_str(line).ok()?;
    let field = |name| entry.get(name).and_then(Value::as_str);
    let kind = match field("MESSAGE_ID")? {
        SLEEP_START => PowerBoundaryKind::Suspend,
        SLEEP_STOP => PowerBoundaryKind::Resume,
        _ => return None,
    };
    let boot = boot_id(field("_BOOT_ID")?)?;
    let monotonic: u64 = field("__MONOTONIC_TIMESTAMP")?.parse().ok()?;
    Some(PowerBoundary {
        kind,
        at: microseconds(entry.get("__REALTIME_TIMESTAMP")?)?,
        source_key: format!("journal:{boot}:{monotonic}"),
    })
}

/// Microseconds since the epoch, which the journal writes as a string in an entry and as a
/// number in the boot list.
fn microseconds(value: &Value) -> Option<Timestamp> {
    let microseconds = match value {
        Value::Number(number) => number.as_i64()?,
        Value::String(text) => text.parse().ok()?,
        _ => return None,
    };
    Timestamp::from_microsecond(microseconds).ok()
}

/// The boots and sleeps of the system journal as a [`PowerBoundaryLog`], read again at each
/// [`read`].
///
/// [`read`]: PowerBoundaryLog::read
pub struct JournalLog<R> {
    read: R,
}

impl<R: Fn(usize) -> Result<JournalOutput, HistoryUnavailable>> JournalLog<R> {
    /// `read` is given the record limit.
    pub fn new(read: R) -> Self {
        Self { read }
    }
}

#[cfg(target_os = "linux")]
impl JournalLog<fn(usize) -> Result<JournalOutput, HistoryUnavailable>> {
    /// The journal of this system, through `journalctl`.
    pub fn of_this_system() -> Self {
        Self::new(journalctl::read)
    }
}

impl<R: Fn(usize) -> Result<JournalOutput, HistoryUnavailable>> PowerBoundaryLog for JournalLog<R> {
    fn origin(&self) -> &'static str {
        JOURNAL_ORIGIN
    }

    fn read(
        &self,
        since: Timestamp,
        record_limit: usize,
    ) -> Result<PowerBoundaries, HistoryUnavailable> {
        journal_boundaries(&(self.read)(record_limit)?, since, record_limit)
    }
}

/// The journal, or the boot of this system when there is no journal here or this user may not
/// read it (spec US7, scenario 2). Its origin is the journal's, so that a failed read names the
/// journal even when the boot time answered.
pub struct JournalOrBootTime<J, B> {
    pub journal: J,
    pub boot_time: B,
}

#[cfg(target_os = "linux")]
impl
    JournalOrBootTime<
        JournalLog<fn(usize) -> Result<JournalOutput, HistoryUnavailable>>,
        BootTimeLog<fn() -> Result<BootReading, HistoryUnavailable>>,
    >
{
    pub fn of_this_system() -> Self {
        Self {
            journal: JournalLog::of_this_system(),
            boot_time: BootTimeLog::of_this_system(),
        }
    }
}

impl<J: PowerBoundaryLog, B: PowerBoundaryLog> PowerBoundaryLog for JournalOrBootTime<J, B> {
    fn origin(&self) -> &'static str {
        self.journal.origin()
    }

    fn misses_sleep(&self) -> bool {
        self.journal.misses_sleep() || self.boot_time.misses_sleep()
    }

    fn read(
        &self,
        since: Timestamp,
        record_limit: usize,
    ) -> Result<PowerBoundaries, HistoryUnavailable> {
        match self.journal.read(since, record_limit) {
            Err(HistoryUnavailable::AccessDenied | HistoryUnavailable::NoSource) => {
                self.boot_time.read(since, record_limit)
            }
            read => read,
        }
    }
}
