use std::collections::VecDeque;
use std::ffi::c_void;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};

use super::redact::redact;
use super::tools::CREATE_NO_WINDOW;

const KEEP_LINES: usize = 200;

pub struct RunOptions {
    pub cwd: PathBuf,
    pub env: Vec<(&'static str, String)>,
    /// Values to mask in every line, e.g. the API token.
    pub secrets: Vec<String>,
    pub timeout: Duration,
    pub cancel: CancellationToken,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Exited(i32),
    Cancelled,
    TimedOut,
}

pub struct RunResult {
    pub outcome: Outcome,
    /// The last lines, already masked.
    pub output: String,
}

/// Owns every process a command starts. Closing it ends all of them, also if this app dies.
struct Job(HANDLE);

// SAFETY: a job handle may be used and closed from any thread.
unsafe impl Send for Job {}
unsafe impl Sync for Job {}

impl Job {
    fn for_child(child: &Child) -> Option<Self> {
        let process = HANDLE(child.raw_handle()?);
        // SAFETY: `process` is a live handle owned by `child`, and `info` matches the class and size passed.
        unsafe {
            let job = Job(CreateJobObjectW(None, None).ok()?);
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job.0,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const c_void,
                size_of_val(&info) as u32,
            )
            .ok()?;
            AssignProcessToJobObject(job.0, process).ok()?;
            Some(job)
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: the handle is owned by this value and closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Runs a shell command and streams each masked output line.
pub async fn run(command: &str, options: RunOptions, on_line: &(dyn Fn(&str) + Send + Sync)) -> RunResult {
    let mut tail = VecDeque::with_capacity(KEEP_LINES);
    let mut emit = |line: &str| {
        let clean = redact(line, &options.secrets);
        on_line(&clean);
        if tail.len() == KEEP_LINES {
            tail.pop_front();
        }
        tail.push_back(clean);
    };

    let outcome = match spawn(command, &options) {
        Ok(child) => supervise(child, &options, &mut emit).await,
        Err(e) => {
            emit(&e.to_string());
            Outcome::Exited(-1)
        }
    };
    RunResult { outcome, output: Vec::from(tail).join("\n") }
}

fn spawn(command: &str, options: &RunOptions) -> std::io::Result<Child> {
    Command::new("cmd.exe")
        // UTF-8 console first, so messages in any Windows language stay readable.
        .raw_arg(format!("/d /s /c \"chcp 65001>nul & {command}\""))
        .current_dir(&options.cwd)
        .env("FORCE_COLOR", "0")
        .envs(options.env.iter().map(|(name, value)| (name, value)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .kill_on_drop(true)
        .spawn()
}

async fn supervise(mut child: Child, options: &RunOptions, emit: &mut (dyn FnMut(&str) + Send)) -> Outcome {
    let mut job = Job::for_child(&child);
    let (sender, mut lines) = mpsc::channel::<String>(256);
    if let Some(stdout) = child.stdout.take() {
        tokio::spawn(read_lines(stdout, sender.clone()));
    }
    if let Some(stderr) = child.stderr.take() {
        tokio::spawn(read_lines(stderr, sender.clone()));
    }
    drop(sender);

    let deadline = tokio::time::sleep(options.timeout);
    tokio::pin!(deadline);
    let outcome = loop {
        tokio::select! {
            Some(line) = lines.recv() => emit(&line),
            status = child.wait() => {
                break Outcome::Exited(status.ok().and_then(|s| s.code()).unwrap_or(-1));
            }
            _ = options.cancel.cancelled() => break Outcome::Cancelled,
            _ = &mut deadline => break Outcome::TimedOut,
        }
    };
    if !matches!(outcome, Outcome::Exited(_)) {
        let _ = child.start_kill();
    }
    // Ends leftover background processes, which would otherwise keep the output pipes open.
    job.take();
    let drain = async {
        while let Some(line) = lines.recv().await {
            emit(&line);
        }
    };
    let _ = tokio::time::timeout(Duration::from_secs(5), drain).await;
    outcome
}

async fn read_lines(mut stream: impl AsyncRead + Unpin, lines: mpsc::Sender<String>) {
    let mut pending = Vec::new();
    let mut chunk = [0u8; 8192];
    while let Ok(read @ 1..) = stream.read(&mut chunk).await {
        pending.extend_from_slice(&chunk[..read]);
        while let Some(end) = pending.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = pending.drain(..=end).collect();
            if lines.send(decode(&line)).await.is_err() {
                return;
            }
        }
    }
    if !pending.is_empty() {
        let _ = lines.send(decode(&pending)).await;
    }
}

/// Text of one line. After a progress redraw (`\r`) only the final state is kept.
fn decode(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let line = text.trim_end_matches(['\r', '\n']);
    line.rsplit('\r').next().unwrap_or_default().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::time::Instant;

    fn options() -> RunOptions {
        RunOptions {
            cwd: std::env::temp_dir(),
            env: vec![],
            secrets: vec![],
            timeout: Duration::from_secs(20),
            cancel: CancellationToken::new(),
        }
    }

    #[tokio::test]
    async fn streams_lines_and_returns_the_exit_code() {
        let lines = Mutex::new(vec![]);
        let result = run("echo one& echo two 1>&2& exit 3", options(), &|l| {
            lines.lock().unwrap().push(l.trim().to_owned())
        })
        .await;
        assert_eq!(result.outcome, Outcome::Exited(3));
        let mut lines = lines.into_inner().unwrap();
        lines.sort();
        assert_eq!(lines, ["one", "two"]);
    }

    #[tokio::test]
    async fn masks_secrets_and_passes_the_environment() {
        let mut o = options();
        o.env = vec![("WU_TEST", "s3cr3t".into())];
        o.secrets = vec!["s3cr3t".into()];
        assert_eq!(run("echo key=%WU_TEST%", o, &|_| {}).await.output, "key=***");
    }

    #[tokio::test]
    async fn keeps_quoted_arguments() {
        let result = run("echo \"a b\" \"c\"", options(), &|_| {}).await;
        assert_eq!(result.output, "\"a b\" \"c\"");
    }

    #[tokio::test]
    async fn cancelling_ends_the_whole_process_tree() {
        let o = options();
        let cancel = o.cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(500)).await;
            cancel.cancel();
        });
        let start = Instant::now();
        let result = run("cmd /c ping -n 30 127.0.0.1", o, &|_| {}).await;
        assert_eq!(result.outcome, Outcome::Cancelled);
        // The drain only ends early when the grandchild holding the pipe is gone.
        assert!(start.elapsed() < Duration::from_secs(4));
    }

    #[tokio::test]
    async fn stops_after_the_timeout() {
        let mut o = options();
        o.timeout = Duration::from_millis(500);
        let result = run("ping -n 30 127.0.0.1", o, &|_| {}).await;
        assert_eq!(result.outcome, Outcome::TimedOut);
    }

    #[test]
    fn keeps_the_last_state_of_a_redrawn_line() {
        assert_eq!(decode(b"10%\r50%\r100%\r\n"), "100%");
    }
}
