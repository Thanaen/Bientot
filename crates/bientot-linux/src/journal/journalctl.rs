//! The system journal through `journalctl`, which every systemd system has, rather than through
//! libsystemd linked into the executable.

use std::io::{ErrorKind, Read};
use std::process::{Command, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use bientot_platform::power_history::{HistoryUnavailable, PowerHistoryRecovery};

use super::{JournalOutput, SLEEP_START, SLEEP_STOP, journalctl_refusal};

/// Past this the runs are killed: the recovery stops waiting then, and leaves no process behind.
const DEADLINE: Duration = PowerHistoryRecovery::READ_TIMEOUT;

pub fn read(record_limit: usize) -> Result<JournalOutput, HistoryUnavailable> {
    let deadline = Instant::now() + DEADLINE;
    let boots = run(&["--list-boots".to_owned()], deadline)?;
    let sleeps = run(
        &[
            "--output-fields=MESSAGE_ID".to_owned(),
            // One more than the limit, which tells a full journal from one with more.
            format!("--lines={}", record_limit.saturating_add(1)),
            format!("MESSAGE_ID={SLEEP_START}"),
            format!("MESSAGE_ID={SLEEP_STOP}"),
        ],
        deadline,
    )?;
    Ok(JournalOutput { boots, sleeps })
}

fn run(args: &[String], deadline: Instant) -> Result<String, HistoryUnavailable> {
    let mut child = Command::new("journalctl")
        .args(["--system", "--output=json", "--no-pager"])
        .args(args)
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
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(HistoryUnavailable::Failed(
                    "journalctl did not answer in time".to_owned(),
                ));
            }
            Err(error) => return Err(HistoryUnavailable::Failed(error.kind().to_string())),
        }
    };
    let text = |pipe: JoinHandle<String>| pipe.join().unwrap_or_default();
    let (stdout, stderr) = (text(stdout), text(stderr));
    match journalctl_refusal(&stderr, status.success()) {
        Some(refusal) => Err(refusal),
        None => Ok(stdout),
    }
}

/// Reads the pipe to its end on a thread of its own, so that a full pipe never stops the child.
fn drain(pipe: Option<impl Read + Send + 'static>) -> JoinHandle<String> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    })
}
