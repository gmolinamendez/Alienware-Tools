//! The app's end: starts the helper when control begins and tells it what the
//! fan loop holds.

use std::ffi::OsString;
use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use alien_backend::{ManualHold, ManualWatch, clean_command};

use super::wire::{self, Message, READY};
use crate::service::instance::{self, ControlLock, once_free};
use crate::service::options::{Tools, WATCH};

const NOT_STARTED: &str = "The safety helper could not be started, so control stays off.";
const GIVING_BACK: &str = "A safety helper is still giving the fans back. Try again in a moment.";
/// Far more than the loop says before a helper that reads takes it.
const UNREAD_LINES: usize = 64;
/// How long a helper may take to say that it watches.
const READY_WAIT: Duration = Duration::from_secs(5);

/// What the fan loop writes to. A thread of its own writes the pipe, so that a
/// helper that does not read never holds the loop up.
#[derive(Debug, Default)]
struct Link {
    pipe: Mutex<Option<SyncSender<String>>>,
    restore_previous: AtomicBool,
    /// Manual mode was said to be held and not yet released.
    held: AtomicBool,
    /// What was last said to be held, to say it again while at work.
    last: Mutex<Option<Message>>,
}

impl Link {
    fn pipe(&self) -> MutexGuard<'_, Option<SyncSender<String>>> {
        self.pipe.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn send(&self, message: &Message) {
        if let Some(pipe) = self.pipe().as_ref() {
            // Full or closed only if the helper is gone or stuck.
            let _ = pipe.try_send(wire::write(message));
        }
    }

    fn connect(&self, mut stdin: ChildStdin) {
        let (lines, received) = mpsc::sync_channel::<String>(UNREAD_LINES);
        self.open(lines);
        thread::spawn(move || {
            for line in received {
                if stdin.write_all(line.as_bytes()).is_err() || stdin.flush().is_err() {
                    break;
                }
            }
        });
    }

    /// A helper new to the pipe knows nothing, and after a failed restore
    /// nothing else would tell it what is held.
    fn open(&self, lines: SyncSender<String>) {
        *self.pipe() = Some(lines);
        self.working();
    }

    fn held(&self, hold: &ManualHold, timed: bool) {
        self.held.store(true, Ordering::SeqCst);
        let message = Message::Held {
            hold: hold.clone(),
            restore_previous: self.restore_previous.load(Ordering::SeqCst),
            timed,
        };
        self.send(&message);
        *self.last() = Some(message);
    }

    fn last(&self) -> MutexGuard<'_, Option<Message>> {
        self.last.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl ManualWatch for Link {
    fn holding(&self, hold: &ManualHold) {
        self.held(hold, true);
    }

    fn waiting(&self, hold: &ManualHold) {
        self.held(hold, false);
    }

    fn released(&self) {
        self.held.store(false, Ordering::SeqCst);
        *self.last() = None;
        self.send(&Message::Released);
    }

    fn working(&self) {
        if let Some(message) = self.last().as_ref() {
            self.send(message);
        }
    }
}

/// The installed app takes no tools folder and always uses the real computer.
fn watch_arguments(tools: &Tools, packaged: bool) -> Vec<OsString> {
    let mut arguments: Vec<OsString> = vec![WATCH.into()];
    if !packaged {
        arguments.push("--hardware".into());
        if let Some(folder) = tools.fan.parent() {
            arguments.extend(["--tools".into(), folder.into()]);
        }
    }
    arguments
}

fn says_ready(stdout: ChildStdout) -> bool {
    let (said, heard) = mpsc::channel();
    thread::spawn(move || {
        let mut line = String::new();
        let read = BufReader::new(stdout.take(16)).read_line(&mut line);
        let _ = said.send(read.is_ok() && line.trim_end() == READY);
    });
    heard.recv_timeout(READY_WAIT).unwrap_or(false)
}

#[derive(Debug)]
pub(crate) struct Guardian {
    program: PathBuf,
    arguments: Vec<OsString>,
    folder: PathBuf,
    link: Arc<Link>,
    lock: Option<ControlLock>,
    helper: Option<Child>,
}

impl Guardian {
    /// `program` is this app and `folder` holds its locks.
    pub(crate) fn new(program: &Path, tools: &Tools, folder: &Path) -> Self {
        Self {
            program: program.to_owned(),
            arguments: watch_arguments(tools, cfg!(feature = "packaged")),
            folder: folder.to_owned(),
            link: Arc::default(),
            lock: None,
            helper: None,
        }
    }

    pub(crate) fn watch(&self) -> Arc<dyn ManualWatch> {
        self.link.clone()
    }

    pub(crate) fn restores_previous(&self, restore: bool) {
        self.link.restore_previous.store(restore, Ordering::SeqCst);
    }

    /// Takes the control lock, waits for a helper that is giving the fans back
    /// and sees that one helper runs. Blocks.
    pub(crate) fn control_begins(&mut self) -> Result<(), &'static str> {
        // The first time, work before control, in the helper's order. Later
        // the control lock is already held while work is awaited: the helper
        // asks for it only once the app is gone, and every wait gives up.
        let work = once_free(|| instance::claim_work(&self.folder), thread::sleep);
        let work = work.map_err(|_| NOT_STARTED)?.ok_or(GIVING_BACK)?;
        if self.lock.is_none() {
            let claimed = instance::claim_control(&self.folder).map_err(|_| NOT_STARTED)?;
            self.lock = Some(claimed.ok_or(GIVING_BACK)?);
        }
        // The helper needs it from here on, the app never does.
        drop(work);
        let running = self.helper.as_mut();
        if running.is_some_and(|helper| matches!(helper.try_wait(), Ok(None))) {
            return Ok(());
        }
        let mut command = clean_command(&self.program);
        command
            .args(&self.arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut helper = command.spawn().map_err(|_| NOT_STARTED)?;
        if !helper.stdout.take().is_some_and(says_ready) {
            // It did not come to watch, so it must not linger.
            let _ = helper.kill();
            return Err(NOT_STARTED);
        }
        self.link.connect(helper.stdin.take().ok_or(NOT_STARTED)?);
        self.helper = Some(helper);
        Ok(())
    }

    /// Lets the helper and the lock go, unless manual mode is still held: then
    /// both stay, for another try or for the app's death.
    pub(crate) fn control_ended(&mut self) {
        if self.link.held.load(Ordering::SeqCst) {
            return;
        }
        // Closing the pipe ends the helper, which holds nothing now.
        *self.link.pipe() = None;
        if let Some(mut helper) = self.helper.take() {
            // Not waited for: it ends by itself.
            let _ = helper.try_wait();
        }
        self.lock = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::options::Options;

    fn guardian(name: &str) -> Guardian {
        let folder = std::env::temp_dir().join(format!("alien-{name}-{}", std::process::id()));
        let tools = Tools {
            fan: folder.join("alienfan-cli.exe"),
            lights: folder.join("alienrgb-cli.exe"),
        };
        Guardian::new(&folder.join("no-such-app.exe"), &tools, &folder)
    }

    #[test]
    fn the_app_and_the_installed_app_accept_what_the_helper_is_started_with() {
        let tools = Tools {
            fan: std::env::temp_dir().join("alienfan-cli.exe"),
            lights: std::env::temp_dir().join("alienrgb-cli.exe"),
        };
        for packaged in [false, true] {
            let read = Options::read_for(watch_arguments(&tools, packaged), packaged);
            assert_eq!(read.map(|options| options.watches()), Ok(true));
        }
    }

    #[test]
    fn control_is_refused_without_a_helper_or_while_another_holds_the_lock()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut alone = guardian("refused");
        assert_eq!(alone.control_begins(), Err(NOT_STARTED));
        alone.control_ended();

        let other = instance::claim_control(&alone.folder)?.ok_or("taken")?;
        assert_eq!(alone.control_begins(), Err(GIVING_BACK));
        drop(other);
        alone.control_ended();
        // A helper at work, with the control lock free or this copy's own.
        let work = instance::claim_work(&alone.folder)?.ok_or("taken")?;
        assert_eq!(alone.control_begins(), Err(GIVING_BACK));
        // Not held while waiting: the helper at work may want it next.
        assert!(alone.lock.is_none());
        assert!(instance::claim_control(&alone.folder)?.is_some());
        drop(work);
        assert_eq!(alone.control_begins(), Err(NOT_STARTED));
        alone.control_ended();
        std::fs::remove_dir_all(&alone.folder)?;
        Ok(())
    }

    #[test]
    fn a_helper_that_died_is_not_taken_for_a_running_one() -> Result<(), Box<dyn std::error::Error>>
    {
        let mut guardian = guardian("died");
        let mut ended = std::process::Command::new(std::env::current_exe()?)
            .arg("--list")
            .stdout(Stdio::null())
            .spawn()?;
        ended.wait()?;
        guardian.helper = Some(ended);

        // Another is started, and here there is no program to start.
        assert_eq!(guardian.control_begins(), Err(NOT_STARTED));
        guardian.control_ended();
        std::fs::remove_dir_all(&guardian.folder)?;
        Ok(())
    }

    #[test]
    fn a_new_helper_is_told_what_is_held() {
        let link = Link::default();
        link.waiting(&ManualHold {
            previous: 160,
            return_mode: None,
            codes: Default::default(),
        });
        let (lines, received) = mpsc::sync_channel(UNREAD_LINES);

        link.open(lines);

        let said: Vec<String> = received.try_iter().collect();
        assert_eq!(said, ["keep 160 - 0 \n"]);
    }

    #[test]
    fn the_lock_and_the_pipe_stay_while_manual_mode_is_held()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut guardian = guardian("kept");
        guardian.lock = instance::claim_control(&guardian.folder)?;
        let (lines, received) = mpsc::sync_channel(UNREAD_LINES);
        *guardian.link.pipe() = Some(lines);
        let hold = ManualHold {
            previous: 160,
            return_mode: None,
            codes: Default::default(),
        };
        let watch = guardian.watch();

        watch.working();
        watch.holding(&hold);
        watch.working();
        guardian.control_ended();
        assert!(guardian.lock.is_some());
        watch.released();
        watch.working();
        guardian.control_ended();

        assert!(guardian.lock.is_none());
        let said: Vec<String> = received.try_iter().collect();
        // Nothing to repeat before the first hold, nor after the release.
        let held = "hold 160 - 0 \n";
        assert_eq!(said, [held, held, "released\n"]);
        std::fs::remove_dir_all(&guardian.folder)?;
        Ok(())
    }
}
