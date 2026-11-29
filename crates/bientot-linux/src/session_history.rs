//! The session history logind gives: when the session of this process opened (research.md, R8;
//! contracts/linux-backends.md, « History »). Linux keeps no record of past locks, so the log
//! gives one `Logon` and says that locks are not recorded: the first-start recovery then
//! rebuilds from the opening, minus the sleep the power history knows, behind the review that
//! says locked time is not known (D-026).

use bientot_platform::power_history::HistoryUnavailable;
use bientot_platform::session_history::{
    LockHistory, SessionBoundaries, SessionBoundary, SessionBoundaryKind, SessionBoundaryLog,
};
use jiff::Timestamp;

/// The ledger origin of the session history read from logind.
pub const SESSION_HISTORY_ORIGIN: &str = "linux-session-history";

/// The `Id` and `Timestamp` properties of a logind session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionOpening {
    pub id: String,
    /// When the session opened, in microseconds since the epoch; 0 when logind does not know.
    pub timestamp_us: u64,
}

/// The session's opening as a `Logon`, when it is at `since` or later, keyed by the session id.
/// An opening logind does not know reads as no source, so that nothing is rebuilt.
pub fn opening_boundaries(
    opening: &SessionOpening,
    since: Timestamp,
) -> Result<SessionBoundaries, HistoryUnavailable> {
    if opening.timestamp_us == 0 {
        return Err(HistoryUnavailable::NoSource);
    }
    let at = i64::try_from(opening.timestamp_us)
        .ok()
        .and_then(|microseconds| Timestamp::from_microsecond(microseconds).ok())
        .ok_or(HistoryUnavailable::Malformed)?;
    let boundaries = (since <= at)
        .then(|| SessionBoundary {
            kind: SessionBoundaryKind::Logon,
            at,
            source_key: format!("logind-session:{}", opening.id),
        })
        .into_iter()
        .collect();
    Ok(SessionBoundaries {
        boundaries,
        complete: true,
    })
}

/// The opening of a logind session as a [`SessionBoundaryLog`], read again at each [`read`].
///
/// [`read`]: SessionBoundaryLog::read
pub struct LogindSessionLog<R> {
    read: R,
}

impl<R: Fn() -> Result<SessionOpening, HistoryUnavailable>> LogindSessionLog<R> {
    pub fn new(read: R) -> Self {
        Self { read }
    }
}

/// The log of the session of this process, found as an install of `kind` can (`SessionLookup`).
#[cfg(target_os = "linux")]
pub fn of_this_session(
    kind: bientot_platform::system::InstallKind,
) -> LogindSessionLog<impl Fn() -> Result<SessionOpening, HistoryUnavailable> + Send + 'static> {
    LogindSessionLog::new(crate::logind::opening_reader(kind))
}

impl<R: Fn() -> Result<SessionOpening, HistoryUnavailable>> SessionBoundaryLog
    for LogindSessionLog<R>
{
    fn origin(&self) -> &'static str {
        SESSION_HISTORY_ORIGIN
    }

    fn lock_history(&self) -> LockHistory {
        LockHistory::NotRecorded
    }

    fn read(
        &self,
        since: Timestamp,
        _record_limit: usize,
    ) -> Result<SessionBoundaries, HistoryUnavailable> {
        opening_boundaries(&(self.read)()?, since)
    }
}

#[cfg(test)]
mod tests;
