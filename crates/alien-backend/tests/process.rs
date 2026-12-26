//! The harmless helper program is this test binary itself: `run_helper` starts
//! it again, filtered to the `helper` test, with a mode after `--`.

use std::error::Error;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use alien_backend::{OutputStream, ProcessError, ProcessLimits, ProcessOutput, run_process};

const MODE_PREFIX: &str = "mode=";
const HELPER_ARGS: [&str; 3] = ["helper", "--exact", "--nocapture"];
const HELPER_SLEEP: Duration = Duration::from_secs(10);
const SHORT_TIMEOUT: Duration = Duration::from_millis(500);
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
        "flood" => {
            let block = vec![b'x'; LARGE];
            io::stdout().write_all(&block)?;
            io::stderr().write_all(&block)?;
        }
        "orphan" => {
            // The child inherits the output pipes and outlives this process.
            Command::new(std::env::current_exe()?)
                .args(HELPER_ARGS)
                .args(["--", "mode=sleep"])
                .spawn()?;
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
    let mut args = HELPER_ARGS.to_vec();
    args.extend(["--", &mode]);
    args.extend(extra);
    Ok(run_process(&std::env::current_exe()?, &args, limits))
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

fn assert_times_out(mode: &str) -> TestResult {
    let limits = ProcessLimits {
        timeout: SHORT_TIMEOUT,
        ..GENEROUS
    };
    let started = Instant::now();
    let result = run_helper(mode, &[], limits)?;

    assert!(matches!(result, Err(ProcessError::Timeout(_))));
    assert!(started.elapsed() < RETURNED_EARLY);
    Ok(())
}

#[test]
fn stops_a_program_that_runs_too_long() -> TestResult {
    assert_times_out("sleep")
}

#[test]
fn times_out_when_a_grandchild_keeps_the_pipes_open() -> TestResult {
    assert_times_out("orphan")
}

#[test]
fn reports_a_program_that_cannot_start() -> TestResult {
    let missing = std::env::current_exe()?.with_file_name("no-such-program.exe");
    let result = run_process(&missing, &[""; 0], GENEROUS);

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
        let result = run_process(Path::new(&program), &[""; 0], GENEROUS);
        assert!(matches!(result, Err(ProcessError::ProgramNotAllowed(_))));
    }
}
