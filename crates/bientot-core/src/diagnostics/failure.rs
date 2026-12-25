//! The failure category the log writes with a failed event, and the export keeps.

use std::error::Error;
use std::io;

use rusqlite::ErrorCode;

use super::named_enum;

named_enum! {
    /// What kind of failure an error is, without its message or any path.
    pub enum FailureCategory {
        Io, Unauthorized, Cancellation, Timeout, Network, InvalidOperation, Database, Other
    }
}

impl FailureCategory {
    /// The category of the first cause in `error`'s chain that tells one: an I/O error by its
    /// kind, an SQLite error by its code. An error with no such cause is `Other`.
    pub fn of(error: &(dyn Error + 'static)) -> Self {
        let mut cause = Some(error);
        while let Some(error) = cause {
            if let Some(error) = error.downcast_ref::<io::Error>() {
                return Self::of_io(error.kind());
            }
            if let Some(error) = error.downcast_ref::<rusqlite::Error>() {
                return error
                    .sqlite_error_code()
                    .map_or(Self::Database, Self::of_sqlite);
            }
            cause = error.source();
        }
        Self::Other
    }

    /// The category named `name`, as the log writes it.
    pub(super) fn parse(name: &str) -> Option<Self> {
        [
            Self::Io,
            Self::Unauthorized,
            Self::Cancellation,
            Self::Timeout,
            Self::Network,
            Self::InvalidOperation,
            Self::Database,
            Self::Other,
        ]
        .into_iter()
        .find(|category| category.name() == name)
    }

    /// The category of a .NET exception, as the logs of the .NET app name it.
    pub(super) fn of_exception(name: &str) -> Self {
        match name {
            "System.IO.IOException" => Self::Io,
            "System.UnauthorizedAccessException" => Self::Unauthorized,
            "System.OperationCanceledException"
            | "System.Threading.Tasks.TaskCanceledException" => Self::Cancellation,
            "System.TimeoutException" => Self::Timeout,
            "System.Net.Http.HttpRequestException" | "System.Net.Sockets.SocketException" => {
                Self::Network
            }
            "System.InvalidOperationException" => Self::InvalidOperation,
            _ => Self::Other,
        }
    }

    fn of_io(kind: io::ErrorKind) -> Self {
        use io::ErrorKind::*;
        match kind {
            PermissionDenied | ReadOnlyFilesystem => Self::Unauthorized,
            TimedOut | WouldBlock => Self::Timeout,
            Interrupted => Self::Cancellation,
            ConnectionRefused | ConnectionReset | ConnectionAborted | NotConnected | AddrInUse
            | AddrNotAvailable | HostUnreachable | NetworkUnreachable | NetworkDown
            | BrokenPipe => Self::Network,
            _ => Self::Io,
        }
    }

    fn of_sqlite(code: ErrorCode) -> Self {
        match code {
            ErrorCode::SystemIoFailure
            | ErrorCode::DiskFull
            | ErrorCode::CannotOpen
            | ErrorCode::NoLargeFileSupport => Self::Io,
            ErrorCode::PermissionDenied | ErrorCode::ReadOnly => Self::Unauthorized,
            ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked => Self::Timeout,
            ErrorCode::OperationInterrupted | ErrorCode::OperationAborted => Self::Cancellation,
            _ => Self::Database,
        }
    }
}
