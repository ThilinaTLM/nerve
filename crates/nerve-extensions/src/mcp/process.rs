//! A stdio server's process, started and closed with pi-mcp's rules: its own process group,
//! stdin closed first, SIGTERM after 500 ms, SIGKILL two seconds later.

use process_wrap::tokio::{ChildWrapper, CommandWrap};
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;
use tokio::process::{ChildStdin, ChildStdout};

const STDIN_GRACE: Duration = Duration::from_millis(500);
#[cfg(unix)]
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);
const STDERR_TAIL_CHARS: usize = 2_000;

pub(crate) struct Process {
    child: Box<dyn ChildWrapper>,
    #[cfg(unix)]
    group: i32,
}

/// The last characters a server wrote to stderr.
#[derive(Clone, Default)]
pub(crate) struct Stderr(Arc<Mutex<String>>);

impl Stderr {
    pub fn tail(&self) -> String {
        self.0.lock().expect("stderr").clone()
    }

    fn push(&self, chunk: &str) {
        let mut tail = self.0.lock().expect("stderr");
        tail.push_str(chunk);
        let excess = tail.chars().count().saturating_sub(STDERR_TAIL_CHARS);
        if let Some((at, _)) = tail.char_indices().nth(excess) {
            tail.drain(..at);
        }
    }
}

/// On Windows `.cmd` shims such as `npx` are only found with their extension.
fn program(command: &str, cwd: &Path) -> std::ffi::OsString {
    if cfg!(windows) {
        let locator = nerve_process::executable::Locator {
            env: std::env::vars().collect(),
            cwd: cwd.to_owned(),
            ..Default::default()
        };
        if let Some(found) = nerve_process::executable::locate(command, &locator) {
            return found.into();
        }
    }
    command.into()
}

impl Process {
    pub fn spawn(
        command: &str,
        args: &[String],
        env: &[(String, String)],
        cwd: &Path,
        stderr: Stderr,
    ) -> Result<(Self, ChildStdout, ChildStdin), String> {
        let mut wrapped = CommandWrap::with_new(program(command, cwd), |c| {
            c.args(args)
                .envs(env.iter().map(|(k, v)| (k, v)))
                .current_dir(cwd)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true);
        });
        #[cfg(unix)]
        wrapped.wrap(process_wrap::tokio::ProcessGroup::leader());
        #[cfg(windows)]
        wrapped.wrap(process_wrap::tokio::JobObject);
        let mut child = wrapped.spawn().map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                format!("spawn {command} ENOENT")
            } else {
                format!("spawn {command} {error}")
            }
        })?;
        let stdout = child.stdout().take().ok_or("the server has no stdout")?;
        let stdin = child.stdin().take().ok_or("the server has no stdin")?;
        if let Some(mut pipe) = child.stderr().take() {
            tokio::spawn(async move {
                let mut buffer = [0u8; 4096];
                while let Ok(read @ 1..) = pipe.read(&mut buffer).await {
                    stderr.push(&String::from_utf8_lossy(&buffer[..read]));
                }
            });
        }
        #[cfg(unix)]
        let group = child.id().map_or(0, |id| id as i32);
        Ok((
            Self {
                child,
                #[cfg(unix)]
                group,
            },
            stdout,
            stdin,
        ))
    }

    #[cfg(unix)]
    fn signal(&self, signal: i32) -> bool {
        // SAFETY: `kill` takes plain integers; the group is one this process created.
        self.group > 0 && unsafe { libc::kill(-self.group, signal) == 0 }
    }

    /// Whether nothing of the server runs any more.
    fn gone(&mut self) -> bool {
        let exited = matches!(self.child.try_wait(), Ok(Some(_)));
        #[cfg(unix)]
        {
            exited && !self.signal(0)
        }
        #[cfg(not(unix))]
        {
            exited
        }
    }

    async fn gone_within(&mut self, time: Duration) -> bool {
        let end = Instant::now() + time;
        loop {
            if self.gone() {
                return true;
            }
            if Instant::now() >= end {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// Call after the transport has closed stdin.
    pub async fn close(mut self) {
        if self.gone_within(STDIN_GRACE).await {
            return;
        }
        #[cfg(unix)]
        {
            self.signal(libc::SIGTERM);
            if self.gone_within(CLOSE_TIMEOUT).await {
                return;
            }
            self.signal(libc::SIGKILL);
        }
        #[cfg(not(unix))]
        if let Err(error) = self.child.start_kill() {
            tracing::warn!(%error, "an MCP server could not be killed");
        }
        self.gone_within(Duration::from_secs(1)).await;
    }
}
