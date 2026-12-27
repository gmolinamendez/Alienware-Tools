//! Runs an external program directly, never through a shell, with a time
//! limit and a size limit on its output.

use std::ffi::{OsStr, OsString};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

const EXIT_POLL_INTERVAL: Duration = Duration::from_millis(10);

#[derive(Debug, Clone, Copy)]
pub struct ProcessLimits {
    pub timeout: Duration,
    /// Applies to standard output and standard error separately.
    pub max_output_bytes: usize,
}

/// What a finished program returned. A non-zero exit code is not an error
/// here: only the caller knows what each program means by it.
#[derive(Debug)]
pub(crate) struct ProcessOutput {
    pub exit_code: Option<i32>,
    pub stdout: Vec<u8>,
    #[cfg_attr(not(test), expect(dead_code, reason = "only the runner tests read it"))]
    pub stderr: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputStream {
    Stdout,
    Stderr,
}

#[derive(Debug, thiserror::Error)]
pub enum ProcessError {
    #[error("program must be an absolute path to an executable: {}", .0.display())]
    ProgramNotAllowed(PathBuf),
    #[error("could not start {}", .program.display())]
    Spawn {
        program: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("the previous run has not finished cleaning up")]
    StillRunning,
    #[error("program did not finish within {0:?}")]
    Timeout(Duration),
    #[error("{stream:?} exceeded {limit} bytes")]
    OutputTooLarge { stream: OutputStream, limit: usize },
    #[error("could not read {stream:?}")]
    Read {
        stream: OutputStream,
        #[source]
        source: io::Error,
    },
    #[error("could not collect the program's output")]
    Collect(#[source] io::Error),
    #[error("could not wait for the program")]
    Wait(#[source] io::Error),
}

#[cfg(test)]
mod tests;

type ReadResult = (OutputStream, io::Result<Vec<u8>>);

/// Held by everything a run leaves working in the background. While a copy is
/// alive the runner starts nothing new, so a stuck program or a pipe held open
/// by a grandchild cannot make threads or processes pile up.
type Slot = Arc<()>;

#[derive(Debug)]
pub(crate) struct ProcessRunner {
    limits: ProcessLimits,
    slot: Slot,
    /// When set, the program sees these variables and no others.
    environment: Option<Vec<(&'static str, OsString)>>,
}

impl ProcessRunner {
    pub fn new(limits: ProcessLimits) -> Self {
        Self {
            limits,
            slot: Arc::new(()),
            environment: None,
        }
    }

    /// Keeps the caller's environment from steering the program.
    pub fn with_environment(self, variables: Vec<(&'static str, OsString)>) -> Self {
        Self {
            environment: Some(variables),
            ..self
        }
    }

    /// Runs `program` with `args` and collects its output.
    ///
    /// The program is killed if it breaks a limit, and the call does not wait
    /// for it to die. Processes it started itself are not killed.
    pub fn run<A: AsRef<OsStr>>(
        &self,
        program: &Path,
        args: &[A],
    ) -> Result<ProcessOutput, ProcessError> {
        if !is_allowed_program(program) {
            return Err(ProcessError::ProgramNotAllowed(program.to_path_buf()));
        }
        // Not safe against two threads racing here; `CliBackend` serialises
        // its calls.
        if Arc::strong_count(&self.slot) > 1 {
            return Err(ProcessError::StillRunning);
        }
        let slot = Arc::clone(&self.slot);

        let started = Instant::now();
        let mut child = spawn(program, args, self.environment.as_deref())?;
        let result = self.collect(&mut child, started, &slot);
        if result.is_err() {
            stop(child, slot);
        }
        result
    }

    fn collect(
        &self,
        child: &mut Child,
        started: Instant,
        slot: &Slot,
    ) -> Result<ProcessOutput, ProcessError> {
        let ProcessLimits {
            timeout,
            max_output_bytes: limit,
        } = self.limits;
        let receiver = read_pipes(child, limit, slot)?;

        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        for _ in 0..2 {
            let remaining = timeout.saturating_sub(started.elapsed());
            let (stream, result) =
                receiver
                    .recv_timeout(remaining)
                    .map_err(|error| match error {
                        RecvTimeoutError::Timeout => ProcessError::Timeout(timeout),
                        RecvTimeoutError::Disconnected => {
                            ProcessError::Collect(io::ErrorKind::BrokenPipe.into())
                        }
                    })?;
            let bytes = result.map_err(|source| ProcessError::Read { stream, source })?;
            if bytes.len() > limit {
                return Err(ProcessError::OutputTooLarge { stream, limit });
            }
            match stream {
                OutputStream::Stdout => stdout = bytes,
                OutputStream::Stderr => stderr = bytes,
            }
        }

        let status = wait_until(child, started, timeout)?;
        Ok(ProcessOutput {
            exit_code: status.code(),
            stdout,
            stderr,
        })
    }
}

fn spawn<A: AsRef<OsStr>>(
    program: &Path,
    args: &[A],
    environment: Option<&[(&'static str, OsString)]>,
) -> Result<Child, ProcessError> {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(variables) = environment {
        command.env_clear();
        command.envs(variables.iter().map(|(name, value)| (name, value)));
    }
    hide_console_window(&mut command);
    command.spawn().map_err(|source| ProcessError::Spawn {
        program: program.to_path_buf(),
        source,
    })
}

/// Rejects relative paths, which would be resolved by searching, and on
/// Windows anything but `.exe`, because batch files run through `cmd.exe`.
fn is_allowed_program(program: &Path) -> bool {
    let is_native = !cfg!(windows)
        || program
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"));
    program.is_absolute() && is_native
}

#[cfg(windows)]
fn hide_console_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console_window(_command: &mut Command) {}

fn read_pipes(
    child: &mut Child,
    limit: usize,
    slot: &Slot,
) -> Result<Receiver<ReadResult>, ProcessError> {
    let (sender, receiver) = mpsc::channel();
    if let Some(pipe) = child.stdout.take() {
        let stream = OutputStream::Stdout;
        read_in_background(pipe, stream, limit, sender.clone(), Arc::clone(slot))?;
    }
    if let Some(pipe) = child.stderr.take() {
        let stream = OutputStream::Stderr;
        read_in_background(pipe, stream, limit, sender, Arc::clone(slot))?;
    }
    Ok(receiver)
}

/// Reads one byte past `limit` at most, so the caller can detect overflow.
fn read_in_background(
    pipe: impl Read + Send + 'static,
    stream: OutputStream,
    limit: usize,
    sender: Sender<ReadResult>,
    slot: Slot,
) -> Result<(), ProcessError> {
    let read = move || {
        let mut bytes = Vec::new();
        let cap = u64::try_from(limit).map_or(u64::MAX, |limit| limit.saturating_add(1));
        let result = pipe.take(cap).read_to_end(&mut bytes).map(|_| bytes);
        // Freed before sending, so a finished run never looks busy.
        drop(slot);
        // The receiver is gone if the call already failed.
        let _ = sender.send((stream, result));
    };
    thread::Builder::new()
        .spawn(read)
        .map(drop)
        .map_err(ProcessError::Collect)
}

fn wait_until(
    child: &mut Child,
    started: Instant,
    timeout: Duration,
) -> Result<ExitStatus, ProcessError> {
    loop {
        if let Some(status) = child.try_wait().map_err(ProcessError::Wait)? {
            return Ok(status);
        }
        if started.elapsed() >= timeout {
            return Err(ProcessError::Timeout(timeout));
        }
        thread::sleep(EXIT_POLL_INTERVAL);
    }
}

/// Kills the program and waits for it elsewhere: one stuck in a driver call
/// can take arbitrarily long to die.
fn stop(mut child: Child, slot: Slot) {
    // Fails harmlessly if the program already exited.
    let _ = child.kill();
    // If no thread can be started there is nothing left to do but let go.
    let _ = thread::Builder::new().spawn(move || {
        let _ = child.wait();
        drop(slot);
    });
}
