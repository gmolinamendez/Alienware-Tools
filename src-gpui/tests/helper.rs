//! The helper as a real process, on the mock backend: it reads its pipe, and
//! the mock is never in manual mode, so nothing is ever written.

// The installed app takes no data folder, and always uses the real computer.
#![cfg(not(feature = "packaged"))]

use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, ChildStdin, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use alien_gpui::service::instance;
use alien_store::Store;

type TestResult = Result<(), Box<dyn std::error::Error>>;

const HELD: &str = "hold 160 160 1 1:160\n";

fn folder(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("alien-helper-{name}-{}", std::process::id()))
}

/// Runs the helper, says `lines` to it, closes the pipe as a dead app would and
/// returns what it reported.
fn said(folder: &Path, lines: &str) -> Result<String, Box<dyn std::error::Error>> {
    let mut helper = Command::new(env!("CARGO_BIN_EXE_alien-gpui"))
        .args(["--watch", "--data-folder"])
        .arg(folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut pipe = helper.stdin.take().ok_or("no pipe")?;
    pipe.write_all(lines.as_bytes())?;
    drop(pipe);
    let output = helper.wait_with_output()?;
    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stdout)?, "ready\n");
    Ok(String::from_utf8(output.stderr)?)
}

#[test]
fn it_acts_only_on_what_is_held_when_the_app_dies() -> TestResult {
    let folder = folder("acts");

    assert!(said(&folder, "")?.contains("Nothing held"));
    assert!(said(&folder, &format!("{HELD}released\n"))?.contains("Nothing held"));
    assert!(said(&folder, HELD)?.contains("Gave back: NotManual"));

    std::fs::remove_dir_all(&folder)?;
    Ok(())
}

#[test]
fn it_leaves_the_machine_to_a_copy_that_has_control() -> TestResult {
    let folder = folder("leaves");
    let lock = instance::claim_control(&folder)?.ok_or("the folder is taken")?;

    assert!(said(&folder, HELD)?.contains("Another copy has control"));

    drop(lock);
    std::fs::remove_dir_all(&folder)?;
    Ok(())
}

/// The app starts it without the caller's environment and without a data
/// folder, so Windows alone has to say where the user's folder is. Nothing is
/// held, so the folder is not touched.
#[test]
fn started_as_the_app_starts_it_it_finds_the_app_s_folder() -> TestResult {
    let program = Path::new(env!("CARGO_BIN_EXE_alien-gpui"));
    let store = Store::for_current_user().ok_or("no user folder")?;
    let folder = store.path();
    let folder = folder.parent().ok_or("no folder")?.display().to_string();

    let output = alien_backend::clean_command(program)
        .arg("--watch")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?
        .wait_with_output()?;

    let said = String::from_utf8(output.stderr)?;
    assert!(
        said.contains(&format!("Watching with {folder}\n")),
        "{said}"
    );
    assert!(said.contains("Nothing held"), "{said}");
    Ok(())
}

/// A helper on the mock that pauses before it gives the fans back, and may
/// take a shorter silence for a hang.
struct Paused {
    process: Child,
    pipe: Option<ChildStdin>,
    reports: BufReader<ChildStderr>,
}

impl Paused {
    fn start(folder: &Path, silence_ms: u32) -> Result<Self, Box<dyn std::error::Error>> {
        let mut process = Command::new(env!("CARGO_BIN_EXE_alien-gpui"))
            .args(["--watch", "--data-folder"])
            .arg(folder)
            .env("ALIEN_HELPER_SILENCE_MS", silence_ms.to_string())
            .env("ALIEN_HELPER_PAUSE_MS", "2000")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let pipe = process.stdin.take();
        let reports = BufReader::new(process.stderr.take().ok_or("no reports")?);
        Ok(Self {
            process,
            pipe,
            reports,
        })
    }

    fn say(&mut self, lines: &str) -> TestResult {
        let pipe = self.pipe.as_mut().ok_or("no pipe")?;
        pipe.write_all(lines.as_bytes())?;
        Ok(pipe.flush()?)
    }

    /// Waits for the next report that starts so.
    fn reports(&mut self, start: &str) -> TestResult {
        let mut line = String::new();
        while !line.starts_with(start) {
            line.clear();
            if self.reports.read_line(&mut line)? == 0 {
                return Err(format!("it ended without {start}").into());
            }
        }
        Ok(())
    }
}

/// The report comes a moment before the lock is let go.
fn at_rest(folder: &Path) -> TestResult {
    let asked = Instant::now();
    while instance::claim_work(folder)?.is_none() {
        assert!(asked.elapsed() < Duration::from_secs(20), "never at rest");
        thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

/// Waits until the helper holds its work lock, then says it is held for the
/// whole pause.
fn at_work(folder: &Path) -> TestResult {
    let asked = Instant::now();
    while instance::claim_work(folder)?.is_some() {
        assert!(asked.elapsed() < Duration::from_secs(20), "never at work");
        thread::sleep(Duration::from_millis(20));
    }
    thread::sleep(Duration::from_secs(1));
    assert!(instance::claim_work(folder)?.is_none(), "let go too soon");
    Ok(())
}

#[test]
fn it_is_at_work_for_the_whole_way_back_after_a_death() -> TestResult {
    let folder = folder("death");
    let mut helper = Paused::start(&folder, 60_000)?;
    helper.say(HELD)?;
    helper.pipe = None;

    at_work(&folder)?;

    helper.reports("Gave back")?;
    assert!(helper.process.wait()?.success());
    assert!(instance::claim_work(&folder)?.is_some());
    std::fs::remove_dir_all(&folder)?;
    Ok(())
}

#[test]
fn after_a_hang_it_is_at_work_and_then_watches_again() -> TestResult {
    let folder = folder("hang");
    // A hung app keeps the control lock all along.
    let lock = instance::claim_control(&folder)?.ok_or("the folder is taken")?;
    let mut helper = Paused::start(&folder, 1500)?;

    for _ in 0..2 {
        helper.say(HELD)?;
        at_work(&folder)?;
        helper.reports("Gave back")?;
        at_rest(&folder)?;
        assert!(helper.process.try_wait()?.is_none(), "it left");
    }
    helper.say("released\n")?;
    helper.pipe = None;

    helper.reports("Nothing held")?;
    assert!(helper.process.wait()?.success());
    drop(lock);
    std::fs::remove_dir_all(&folder)?;
    Ok(())
}
