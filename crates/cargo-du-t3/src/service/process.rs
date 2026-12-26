//! Bounded Unix child-process execution for every nested Cargo invocation.
//!
//! Each nested `cargo` command runs in its own Unix process group
//! (`process_group(0)`) under a wall-clock deadline watchdog: stdout and
//! stderr are drained concurrently (so neither pipe can ever deadlock), the
//! whole process group receives `SIGTERM` and then `SIGKILL` when the
//! deadline fires or when the caller stops early, and the direct child is
//! always reaped. This keeps a wedged or over-long Cargo from hanging the
//! language server, the MCP server, or CLI queries forever. The driver keeps
//! its dependency surface at `serde` + `serde_json` only, so `kill` is
//! declared directly instead of pulling in `libc`.

use std::io::{BufRead, BufReader, ErrorKind, Read};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// The graceful process-group termination signal.
const SIGTERM: i32 = 15;

/// The uncatchable process-group kill signal.
const SIGKILL: i32 = 9;

/// Maximum retained bytes of captured command output (tail, UTF-8 boundary
/// safe).
const OUTPUT_TAIL_CAP: usize = 64 * 1024;

/// Grace period between `SIGTERM` and `SIGKILL` for one process group.
const KILL_GRACE: Duration = Duration::from_millis(250);

unsafe extern "C" {
    /// Direct `kill(2)` declaration (the driver never links `libc`); a
    /// negative pid targets the whole process group.
    fn kill(pid: i32, sig: i32) -> i32;
}

/// Best-effort signal to the whole process group led by `pid`.
fn kill_group(pid: i32, sig: i32) {
    unsafe {
        kill(-pid, sig);
    }
}

/// Read a whole-second timeout from `var`, falling back to `default`.
///
/// Unparsable or non-positive values fall back to the default instead of
/// silently disabling the deadline.
pub(crate) fn env_timeout_secs(var: &str, default: u64) -> u64 {
    std::env::var(var)
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(default)
}

/// A capped FIFO byte buffer retaining only the most recent `cap` bytes.
struct ByteTail {
    bytes: Vec<u8>,
    cap: usize,
}

impl ByteTail {
    /// Create an empty tail buffer capped at `cap` bytes.
    fn new(cap: usize) -> Self {
        Self {
            bytes: Vec::new(),
            cap,
        }
    }

    /// Append `chunk`, dropping the oldest bytes once the cap is exceeded.
    fn push_all(&mut self, chunk: &[u8]) {
        self.bytes.extend_from_slice(chunk);
        if self.bytes.len() > self.cap {
            let drop_count = self.bytes.len() - self.cap;
            self.bytes.drain(..drop_count);
        }
    }

    /// Render the retained bytes as lossy UTF-8 text.
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.bytes).into_owned()
    }
}

/// Trim the last 64 KiB of `bytes`, splitting on a UTF-8 boundary.
pub(crate) fn tail_text(bytes: &[u8]) -> String {
    let start = bytes.len().saturating_sub(OUTPUT_TAIL_CAP);
    let mut start = start;
    while start < bytes.len() && (bytes[start] & 0xC0) == 0x80 {
        start += 1;
    }
    String::from_utf8_lossy(&bytes[start..]).into_owned()
}

/// The shared plumbing of one bounded child run: process-group spawn,
/// concurrent stderr drain, and a deadline watchdog that kills the whole
/// process group.
struct BoundedChild {
    child: Child,
    pid: i32,
    stderr_tail: Arc<Mutex<ByteTail>>,
    done: Arc<AtomicBool>,
    timed_out: Arc<AtomicBool>,
    stderr_thread: thread::JoinHandle<()>,
    watchdog: thread::JoinHandle<()>,
}

/// The outcome of one bounded child run after reaping.
struct FinishOutcome {
    /// Exit code, or `None` when the process group was killed.
    exit_code: Option<i32>,
    /// Tail-captured stderr text.
    stderr_tail: String,
    /// Whether the deadline watchdog fired.
    timed_out: bool,
}

impl BoundedChild {
    /// Spawn `cmd` in its own Unix process group with piped stdout/stderr,
    /// start the concurrent stderr drain and the deadline watchdog.
    fn spawn(cmd: &mut Command, timeout: Duration) -> Result<Self, String> {
        into_own_group(cmd);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd
            .spawn()
            .map_err(|err| format!("cannot spawn cargo process: {err}"))?;
        let pid = child.id() as i32;
        let stderr_pipe = child.stderr.take().expect("stderr piped");
        let stderr_tail = Arc::new(Mutex::new(ByteTail::new(OUTPUT_TAIL_CAP)));
        let done = Arc::new(AtomicBool::new(false));
        let timed_out = Arc::new(AtomicBool::new(false));

        let tail = stderr_tail.clone();
        let stderr_thread = thread::Builder::new()
            .name("du-t3-drain".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let mut reader = BufReader::new(stderr_pipe);
                let mut chunk = [0u8; 8192];
                loop {
                    match reader.read(&mut chunk) {
                        Ok(0) => break,
                        Ok(n) => {
                            let mut guard = tail
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner());
                            guard.push_all(&chunk[..n]);
                        }
                        Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
            })
            .map_err(|err| {
                let _ = child.kill();
                let _ = child.wait();
                format!("cannot spawn stderr drain thread: {err}")
            })?;

        let watchdog_done = done.clone();
        let watchdog_timed_out = timed_out.clone();
        let watchdog = thread::Builder::new()
            .name("du-t3-deadline".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let start = Instant::now();
                loop {
                    if watchdog_done.load(Ordering::SeqCst) {
                        return;
                    }
                    if start.elapsed() >= timeout {
                        watchdog_timed_out.store(true, Ordering::SeqCst);
                        kill_group(pid, SIGTERM);
                        thread::sleep(KILL_GRACE);
                        if !watchdog_done.load(Ordering::SeqCst) {
                            kill_group(pid, SIGKILL);
                        }
                        return;
                    }
                    thread::sleep(Duration::from_millis(50));
                }
            })
            .map_err(|err| {
                let _ = child.kill();
                let _ = child.wait();
                format!("cannot spawn deadline watchdog thread: {err}")
            })?;

        Ok(Self {
            child,
            pid,
            stderr_tail,
            done,
            timed_out,
            stderr_thread,
            watchdog,
        })
    }

    /// Take the stdout pipe for the caller to drain.
    fn take_stdout(&mut self) -> Option<std::process::ChildStdout> {
        self.child.stdout.take()
    }

    /// Signal the process group (TERM, brief grace, then KILL) when `killed`,
    /// join both helper threads, and reap the direct child.
    fn finish(mut self, killed: bool) -> FinishOutcome {
        self.done.store(true, Ordering::SeqCst);
        if killed {
            kill_group(self.pid, SIGTERM);
            thread::sleep(KILL_GRACE);
            kill_group(self.pid, SIGKILL);
            thread::sleep(Duration::from_millis(50));
        }
        let _ = self.stderr_thread.join();
        let _ = self.watchdog.join();
        let status = self.child.wait();
        let stderr_tail = self
            .stderr_tail
            .lock()
            .map(|tail| tail.text())
            .unwrap_or_default();
        FinishOutcome {
            exit_code: status.ok().and_then(|status| status.code()),
            stderr_tail,
            timed_out: self.timed_out.load(Ordering::SeqCst),
        }
    }
}

/// Put the child in its own Unix process group so the whole tree is
/// signalable with one `kill(-pgid, ...)` call.
fn into_own_group(cmd: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(not(unix))]
    {
        let _ = cmd;
    }
}

/// The outcome of one fully captured bounded child run.
pub(crate) struct BoundedRun {
    /// Exit code, or `None` when the deadline watchdog killed the group.
    pub exit_code: Option<i32>,
    /// Complete captured stdout bytes.
    pub stdout: Vec<u8>,
    /// Tail-captured stderr text (UTF-8 boundary safe).
    pub stderr_tail: String,
    /// Whether the deadline watchdog fired and killed the process group.
    pub timed_out: bool,
}

impl BoundedRun {
    /// Whether the child exited successfully.
    pub fn success(&self) -> bool {
        !self.timed_out && self.exit_code == Some(0)
    }
}

/// Run `cmd` to completion (or until the deadline), capturing all stdout and
/// tail-capturing stderr, and killing the whole process group on expiry.
pub(crate) fn run_bounded(cmd: &mut Command, timeout: Duration) -> Result<BoundedRun, String> {
    let mut bounded = BoundedChild::spawn(cmd, timeout)?;
    let mut stdout = Vec::new();
    if let Some(pipe) = bounded.take_stdout() {
        let mut reader = BufReader::new(pipe);
        let mut chunk = [0u8; 8192];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => stdout.extend_from_slice(&chunk[..n]),
                Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
    }
    let outcome = bounded.finish(false);
    Ok(BoundedRun {
        exit_code: outcome.exit_code,
        stdout,
        stderr_tail: outcome.stderr_tail,
        timed_out: outcome.timed_out,
    })
}

/// The outcome of one bounded streaming child run.
pub(crate) struct StreamRun {
    /// Tail-captured stderr text (UTF-8 boundary safe).
    pub stderr_tail: String,
    /// Whether the deadline watchdog fired.
    pub timed_out: bool,
    /// Whether the line callback ended the stream early.
    pub stopped_early: bool,
}

/// Run `cmd`, stream its stdout line by line into `on_line` (which returns
/// `true` to stop early), drain stderr concurrently, and enforce `timeout`.
///
/// On an early stop or a deadline expiry the whole process group is killed
/// (TERM, grace, KILL) and the direct child is reaped, so a long-running
/// Cargo never spends time compiling units the caller does not need.
pub(crate) fn stream_bounded(
    cmd: &mut Command,
    timeout: Duration,
    on_line: &mut dyn FnMut(&str) -> bool,
) -> Result<StreamRun, String> {
    let mut bounded = BoundedChild::spawn(cmd, timeout)?;
    let mut stopped_early = false;
    if let Some(pipe) = bounded.take_stdout() {
        let mut reader = BufReader::new(pipe);
        loop {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => {
                    let trimmed = line.trim_end_matches(['\n', '\r']);
                    if on_line(trimmed) {
                        stopped_early = true;
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    }
    let outcome = bounded.finish(stopped_early);
    Ok(StreamRun {
        stderr_tail: outcome.stderr_tail,
        timed_out: outcome.timed_out,
        stopped_early,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fast command reports its exit code and never trips the watchdog.
    #[test]
    fn run_bounded_reports_exit_code() {
        let mut cmd = Command::new("/bin/sh");
        cmd.arg("-c").arg("true");
        let run = run_bounded(&mut cmd, Duration::from_secs(30)).expect("run /bin/sh -c true");
        assert!(!run.timed_out, "a fast command must not time out");
        assert_eq!(run.exit_code, Some(0), "`true` must exit 0");
        assert!(run.success(), "`true` must count as success");
    }

    /// A hanging command is killed at the deadline and its process group is
    /// reaped instead of hanging the caller forever.
    #[test]
    fn run_bounded_kills_hanging_command_at_deadline() {
        let mut cmd = Command::new("/bin/sleep");
        cmd.arg("120");
        let started = Instant::now();
        let run = run_bounded(&mut cmd, Duration::from_millis(300)).expect("run /bin/sleep");
        assert!(run.timed_out, "the deadline watchdog must fire");
        assert_eq!(run.exit_code, None, "a killed child has no exit code");
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the killer must return promptly, took {:?}",
            started.elapsed()
        );
    }

    /// A failing command reports its non-zero exit code and stderr tail.
    #[test]
    fn run_bounded_captures_stderr_tail() {
        let mut cmd = Command::new("/bin/sh");
        cmd.arg("-c").arg("echo boom 1>&2; exit 3");
        let run = run_bounded(&mut cmd, Duration::from_secs(30)).expect("run failing sh");
        assert_eq!(run.exit_code, Some(3), "the script must exit 3");
        assert!(
            run.stderr_tail.contains("boom"),
            "stderr tail must capture the message: {:?}",
            run.stderr_tail
        );
    }

    /// Streaming stops as soon as the callback asks and kills the rest of the
    /// process tree, capturing stderr observed before the stop. The stderr
    /// line is written BEFORE the stdout trigger line so the kill can never
    /// race away the stderr write.
    #[test]
    fn stream_bounded_stops_early_and_kills_tree() {
        let mut cmd = Command::new("/bin/sh");
        cmd.arg("-c").arg("echo noise 1>&2; echo first; sleep 120");
        let started = Instant::now();
        let mut seen_first = false;
        let run = stream_bounded(&mut cmd, Duration::from_secs(30), &mut |line| {
            if line == "first" {
                seen_first = true;
                return true;
            }
            false
        })
        .expect("run streaming sh");
        assert!(seen_first, "the first stdout line must reach the callback");
        assert!(run.stopped_early, "the callback must stop the stream");
        assert!(!run.timed_out, "an early stop is not a timeout");
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "the early stop must return promptly, took {:?}",
            started.elapsed()
        );
        assert!(
            run.stderr_tail.contains("noise"),
            "stderr must drain concurrently: {:?}",
            run.stderr_tail
        );
    }

    /// A stream whose command never writes still respects the deadline.
    #[test]
    fn stream_bounded_deadline_fires_on_silent_hang() {
        let mut cmd = Command::new("/bin/sleep");
        cmd.arg("120");
        let run = stream_bounded(&mut cmd, Duration::from_millis(300), &mut |_| false)
            .expect("run silent hang");
        assert!(run.timed_out, "the deadline watchdog must fire");
        assert!(
            !run.stopped_early,
            "a deadline kill is not an early stop"
        );
    }

    /// `tail_text` keeps only the last cap bytes and splits on UTF-8
    /// boundaries.
    #[test]
    fn tail_text_splits_utf8_boundaries() {
        let mut bytes = vec![b'x'; OUTPUT_TAIL_CAP * 2];
        bytes.extend_from_slice("é".as_bytes());
        let tail = tail_text(&bytes);
        assert!(tail.starts_with('x'), "tail keeps trailing bytes");
        assert!(tail.ends_with('é'), "tail must not split a char");
        assert!(tail.len() <= OUTPUT_TAIL_CAP + 2, "tail stays capped");
    }
}