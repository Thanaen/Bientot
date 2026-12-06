//! The system journal through `journalctl`, which every systemd system has, rather than through
//! libsystemd linked into the executable.

use std::io::{ErrorKind, Read};
use std::process::{Child, Command, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use bientot_platform::power_history::{HistoryUnavailable, PowerHistoryRecovery};

use super::{JournalOutput, SLEEP_START, SLEEP_STOP, journalctl_refusal};
use crate::process;

/// Past this the runs are killed: the recovery stops waiting then, and leaves no process behind.
const DEADLINE: Duration = PowerHistoryRecovery::READ_TIMEOUT;

/// Startup waits for this read: both queries run at once, and each is collected as soon as it
/// exits (docs/perf/startup.md).
pub fn read(record_limit: usize) -> Result<JournalOutput, HistoryUnavailable> {
    read_with(|| Command::new("journalctl"), record_limit)
}

fn read_with(
    journalctl: impl Fn() -> Command,
    record_limit: usize,
) -> Result<JournalOutput, HistoryUnavailable> {
    let deadline = Instant::now() + DEADLINE;
    let query = |args: &[&str]| {
        let mut command = journalctl();
        command
            .args(["--system", "--output=json", "--no-pager"])
            .args(args);
        command
    };
    // One more than the limit, which tells a full journal from one with more.
    let lines = format!("--lines={}", record_limit.saturating_add(1));
    let start = format!("MESSAGE_ID={SLEEP_START}");
    let stop = format!("MESSAGE_ID={SLEEP_STOP}");
    let boots = Run::start(query(&["--list-boots"]))?;
    let sleeps = Run::start(query(&[
        "--output-fields=MESSAGE_ID",
        &lines,
        &start,
        &stop,
    ]));
    // A failed boot list ends the read at once: dropping the other run kills it.
    let boots = boots.finish(deadline)?;
    let sleeps = sleeps?.finish(deadline)?;
    Ok(JournalOutput { boots, sleeps })
}

/// A query running, with its two pipes read to their end on threads of their own, so that a
/// full pipe never stops the child.
struct Run {
    child: Reaped,
    stdout: JoinHandle<String>,
    stderr: JoinHandle<String>,
}

impl Run {
    fn start(mut command: Command) -> Result<Self, HistoryUnavailable> {
        let mut child = command
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| match error.kind() {
                ErrorKind::NotFound => HistoryUnavailable::NoSource,
                kind => HistoryUnavailable::Failed(kind.to_string()),
            })?;
        let stdout = drain(child.stdout.take());
        let stderr = drain(child.stderr.take());
        Ok(Self {
            child: Reaped(child),
            stdout,
            stderr,
        })
    }

    /// Its standard output once it has exited, or why there is none. A child still running at
    /// `deadline` is killed.
    fn finish(self, deadline: Instant) -> Result<String, HistoryUnavailable> {
        let Self {
            mut child,
            stdout,
            stderr,
        } = self;
        let left = deadline.saturating_duration_since(Instant::now());
        // `try_wait`, not `wait`: without a pidfd or `/proc` this wait can return early, and the
        // deadline still holds then.
        process::wait_for_exit(child.0.id(), left);
        let status = match child.0.try_wait() {
            Ok(Some(status)) => status,
            Ok(None) => {
                return Err(HistoryUnavailable::Failed(
                    "journalctl did not answer in time".to_owned(),
                ));
            }
            Err(error) => return Err(HistoryUnavailable::Failed(error.kind().to_string())),
        };
        let text = |pipe: JoinHandle<String>| pipe.join().unwrap_or_default();
        let (stdout, stderr) = (text(stdout), text(stderr));
        match journalctl_refusal(&stderr, status.success()) {
            Some(refusal) => Err(refusal),
            None => Ok(stdout),
        }
    }
}

/// A child that is killed and reaped when dropped, so that no path leaves it running.
struct Reaped(Child);

impl Drop for Reaped {
    fn drop(&mut self) {
        // Both are harmless on a child already reaped.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn drain(pipe: Option<impl Read + Send + 'static>) -> JoinHandle<String> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::time::{Duration, Instant};

    use bientot_platform::power_history::HistoryUnavailable;

    use super::{Run, read_with};

    fn shell(script: &str) -> Run {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        Run::start(command).unwrap()
    }

    /// Each query of this stand-in for `journalctl` waits for the other to have started, so the
    /// read ends only if both run at once; one after the other, it would reach the deadline.
    #[test]
    fn the_read_runs_both_queries_at_once() {
        let folder = tempfile::tempdir().unwrap();
        let marks = folder.path().display();
        let script = folder.path().join("journalctl");
        std::fs::write(
            &script,
            format!(
                "case \"$*\" in\n\
                 *--list-boots*) touch '{marks}/boots'; until [ -e '{marks}/sleeps' ]; do sleep 0.01; done; echo boots ;;\n\
                 *) touch '{marks}/sleeps'; until [ -e '{marks}/boots' ]; do sleep 0.01; done; echo sleeps ;;\n\
                 esac\n"
            ),
        )
        .unwrap();
        // Read by `sh` rather than executed, so that no other test's child can hold it open
        // for writing as it starts (ETXTBSY).
        let output = read_with(
            || {
                let mut command = Command::new("sh");
                command.arg(&script);
                command
            },
            10,
        )
        .unwrap();
        assert_eq!(
            (output.boots.as_str(), output.sleeps.as_str()),
            ("boots\n", "sleeps\n")
        );
    }

    #[test]
    fn a_run_gives_its_output_once_it_exits() {
        let run = shell("echo boots");
        assert_eq!(
            run.finish(Instant::now() + Duration::from_secs(5)),
            Ok("boots\n".to_owned())
        );
    }

    #[test]
    fn a_run_that_fails_gives_the_first_line_of_its_error() {
        let run = shell("echo; echo 'Failed to seek: Bad message' >&2; exit 1");
        assert_eq!(
            run.finish(Instant::now() + Duration::from_secs(5)),
            Err(HistoryUnavailable::Failed(
                "Failed to seek: Bad message".to_owned()
            ))
        );
    }

    #[test]
    fn a_run_past_the_deadline_is_killed() {
        let started = Instant::now();
        let run = shell("exec sleep 30");
        assert_eq!(
            run.finish(started + Duration::from_millis(100)),
            Err(HistoryUnavailable::Failed(
                "journalctl did not answer in time".to_owned()
            ))
        );
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_missing_program_is_no_source() {
        assert!(matches!(
            Run::start(Command::new("bientot-no-such-program")),
            Err(HistoryUnavailable::NoSource)
        ));
    }
}
