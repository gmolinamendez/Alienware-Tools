//! The harmless helper program is this test binary itself: `run_helper` starts
//! it again, filtered to the `helper` test, with a mode after `--`.

use std::error::Error;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use super::*;

const MODE_PREFIX: &str = "mode=";
const HELPER_ARGS: [&str; 3] = ["process::tests::helper", "--exact", "--nocapture"];
const HELPER_SLEEP: Duration = Duration::from_secs(10);
/// How long the grandchild lives if the test never lets it go.
const ORPHAN_LIFE: Duration = Duration::from_secs(60);
/// Time for the helper to start its grandchild, also on a busy machine.
const ORPHAN_TIMEOUT: Duration = Duration::from_secs(5);
/// Far above the timeout but below the sleep, so a slow machine does not fail.
const RETURNED_EARLY: Duration = Duration::from_secs(8);
const LARGE: usize = 1 << 20;

const GENEROUS: ProcessLimits = ProcessLimits {
    timeout: Duration::from_secs(30),
    max_output_bytes: 4 * LARGE,
};

type TestResult = Result<(), Box<dyn Error>>;

#[test]
fn helper() -> TestResult {
    let args: Vec<String> = std::env::args().collect();
    let Some(mode) = args.iter().find_map(|arg| arg.strip_prefix(MODE_PREFIX)) else {
        return Ok(());
    };
    match mode {
        "echo" => {
            for arg in &args {
                println!("[{arg}]");
            }
        }
        "fail" => {
            eprintln!("helper failed");
            std::process::exit(3);
        }
        "sleep" => thread::sleep(HELPER_SLEEP),
        "wait" => {
            let address = args.last().ok_or("missing address")?;
            let mut until_closed = TcpStream::connect(address)?;
            until_closed.set_read_timeout(Some(ORPHAN_LIFE))?;
            // Ends when the test closes its end, or has not for too long.
            let _ = until_closed.read(&mut [0]);
        }
        "flood" => {
            let block = vec![b'x'; LARGE];
            io::stdout().write_all(&block)?;
            io::stderr().write_all(&block)?;
        }
        "connect" => {
            let address = args.last().ok_or("missing address")?;
            let _open_until_exit = TcpStream::connect(address)?;
            thread::sleep(HELPER_SLEEP);
        }
        "orphan" => {
            // The child inherits the output pipes and outlives this process.
            Command::new(std::env::current_exe()?)
                .args(HELPER_ARGS)
                .args(["--", "mode=wait"])
                .args(args.last())
                .spawn()?;
        }
        "surroundings" => {
            println!("folder:{}", std::env::current_dir()?.display());
            for (name, value) in std::env::vars_os() {
                println!("variable:{}={}", name.display(), value.display());
            }
        }
        // Runs `surroundings` from a process whose own are planted.
        "run" => {
            let seen = run_helper("surroundings", &[], GENEROUS)??;
            io::stdout().write_all(&seen.stdout)?;
        }
        other => return Err(format!("unknown helper mode {other}").into()),
    }
    std::process::exit(0);
}

fn run_helper(
    mode: &str,
    extra: &[&str],
    limits: ProcessLimits,
) -> Result<Result<ProcessOutput, ProcessError>, io::Error> {
    let mode = format!("{MODE_PREFIX}{mode}");
    run_with(&ProcessRunner::new(limits), &mode, extra)
}

fn run_with(
    runner: &ProcessRunner,
    mode: &str,
    extra: &[&str],
) -> Result<Result<ProcessOutput, ProcessError>, io::Error> {
    let mut args = HELPER_ARGS.to_vec();
    args.extend(["--", mode]);
    args.extend(extra);
    Ok(runner.run(&std::env::current_exe()?, &args))
}

#[test]
fn passes_arguments_through_without_a_shell() -> TestResult {
    let tricky = r#"two words "quoted" & echo %PATH% | more"#;
    let output = run_helper("echo", &[tricky], GENEROUS)??;

    assert_eq!(output.exit_code, Some(0));
    assert!(String::from_utf8(output.stdout)?.contains(&format!("[{tricky}]")));
    Ok(())
}

#[test]
fn returns_a_non_zero_exit_code_and_standard_error() -> TestResult {
    let output = run_helper("fail", &[], GENEROUS)??;

    assert_eq!(output.exit_code, Some(3));
    assert!(String::from_utf8(output.stderr)?.contains("helper failed"));
    Ok(())
}

#[test]
fn collects_large_output_on_both_streams() -> TestResult {
    let output = run_helper("flood", &[], GENEROUS)??;

    assert!(output.stdout.len() >= LARGE);
    assert_eq!(output.stderr.len(), LARGE);
    Ok(())
}

#[test]
fn rejects_output_over_the_limit() -> TestResult {
    let limits = ProcessLimits {
        max_output_bytes: 1024,
        ..GENEROUS
    };
    let result = run_helper("flood", &[], limits)?;

    assert!(matches!(
        result,
        Err(ProcessError::OutputTooLarge {
            stream: OutputStream::Stdout | OutputStream::Stderr,
            limit: 1024,
        })
    ));
    Ok(())
}

#[test]
fn kills_a_program_that_runs_too_long() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?.to_string();
    let limits = ProcessLimits {
        // Long enough for the helper to start and connect.
        timeout: Duration::from_secs(2),
        ..GENEROUS
    };
    let started = Instant::now();

    let result = run_helper("connect", &[&address], limits)?;

    assert!(matches!(result, Err(ProcessError::Timeout(_))));
    let (mut connection, _) = listener.accept()?;
    connection.set_read_timeout(Some(RETURNED_EARLY))?;
    // The socket closes, cleanly or by reset, only when the helper is gone.
    let closed = match connection.read(&mut [0]) {
        Ok(read) => read == 0,
        Err(error) => error.kind() == io::ErrorKind::ConnectionReset,
    };
    assert!(closed);
    assert!(started.elapsed() < HELPER_SLEEP);
    Ok(())
}

/// Fails, rather than waits for ever, if nobody connects.
fn connection_within(listener: &TcpListener, limit: Duration) -> io::Result<TcpStream> {
    listener.set_nonblocking(true)?;
    let asked = Instant::now();
    loop {
        match listener.accept() {
            Err(error) if error.kind() == io::ErrorKind::WouldBlock && asked.elapsed() < limit => {
                thread::sleep(Duration::from_millis(20));
            }
            accepted => return accepted.map(|(connection, _)| connection),
        }
    }
}

#[test]
fn starts_nothing_new_while_a_grandchild_keeps_the_pipes_open() -> TestResult {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = listener.local_addr()?.to_string();
    let runner = ProcessRunner::new(ProcessLimits {
        timeout: ORPHAN_TIMEOUT,
        ..GENEROUS
    });
    let orphan = format!("{MODE_PREFIX}orphan");
    let echo = format!("{MODE_PREFIX}echo");
    let started = Instant::now();

    let first = run_with(&runner, &orphan, &[&address])?;
    assert!(matches!(first, Err(ProcessError::Timeout(_))));
    // The grandchild is running, and stays until this connection is closed.
    let connection = connection_within(&listener, ORPHAN_TIMEOUT)?;
    let second = run_with(&runner, &echo, &[])?;

    assert!(matches!(second, Err(ProcessError::StillRunning)));
    // Neither call waited for the grandchild.
    assert!(started.elapsed() < ORPHAN_LIFE);
    // Once the grandchild exits, the runner works again.
    drop(connection);
    let released = Instant::now();
    let mut third = run_with(&runner, &echo, &[])?;
    while matches!(third, Err(ProcessError::StillRunning)) && released.elapsed() < ORPHAN_LIFE / 2 {
        thread::sleep(Duration::from_millis(20));
        third = run_with(&runner, &echo, &[])?;
    }
    assert!(!matches!(third, Err(ProcessError::StillRunning)));
    Ok(())
}

#[test]
fn reports_a_program_that_cannot_start() -> TestResult {
    let missing = std::env::current_exe()?.with_file_name("no-such-program.exe");
    let result = ProcessRunner::new(GENEROUS).run(&missing, &[""; 0]);

    assert!(matches!(result, Err(ProcessError::Spawn { .. })));
    Ok(())
}

#[test]
fn rejects_relative_paths_and_batch_files() {
    let mut rejected = vec![PathBuf::from("tool.exe")];
    if cfg!(windows) {
        rejected.push(PathBuf::from(r"C:\tools\tool.bat"));
        rejected.push(PathBuf::from(r"C:\tools\tool.CMD"));
        rejected.push(PathBuf::from(r"C:\tools\tool.bat."));
    }

    for program in rejected {
        let result = ProcessRunner::new(GENEROUS).run(Path::new(&program), &[""; 0]);
        assert!(matches!(result, Err(ProcessError::ProgramNotAllowed(_))));
    }
}

#[cfg(windows)]
#[test]
fn a_planted_path_and_current_folder_are_not_seen_by_the_program() -> TestResult {
    let planted = std::env::temp_dir();
    let caller = Command::new(std::env::current_exe()?)
        .args(HELPER_ARGS)
        .args(["--", "mode=run"])
        .current_dir(&planted)
        .env("PATH", &planted)
        .env("ALIEN_TEST_PLANTED", &planted)
        .output()?;
    let report = String::from_utf8(caller.stdout)?.to_lowercase();
    let lines = |prefix: &'static str| report.lines().filter_map(move |l| l.strip_prefix(prefix));

    let windows = windows_folder().ok_or("no Windows folder")?;
    let windows = windows.display().to_string().to_lowercase();
    let drive = windows.get(..2).ok_or("no drive")?;
    let mut expected = vec![
        format!("path={windows}\\system32"),
        format!("systemdrive={drive}"),
        format!("systemroot={windows}"),
        format!("windir={windows}"),
    ];
    expected.sort();
    let mut variables: Vec<&str> = lines("variable:").filter(|v| !v.starts_with('=')).collect();
    variables.sort_unstable();
    assert_eq!(variables, expected, "{report}");

    let own = std::env::current_exe()?;
    let own = own.parent().ok_or("no folder")?.display().to_string();
    assert_eq!(lines("folder:").collect::<Vec<_>>(), [own.to_lowercase()]);
    Ok(())
}
