//! The app's end: starts the helper when control begins and tells it what the
//! fan loop holds.

use std::ffi::OsString;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use alien_backend::{ManualHold, ManualWatch, clean_command};

use super::wire::{self, Message};
use crate::service::instance::{self, ControlLock};
use crate::service::options::{Tools, WATCH};

const NOT_STARTED: &str = "The safety helper could not be started, so control stays off.";
const GIVING_BACK: &str =
    "The fans are still being given back after the app ended. Try again in a moment.";
/// Far more than the loop says before a helper that reads takes it.
const UNREAD_LINES: usize = 64;

/// What the fan loop writes to. A thread of its own writes the pipe, so that a
/// helper that does not read never holds the loop up.
#[derive(Debug, Default)]
struct Link {
    pipe: Mutex<Option<SyncSender<String>>>,
    restore_previous: AtomicBool,
    /// Manual mode was said to be held and not yet released.
    held: AtomicBool,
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
        *self.pipe() = Some(lines);
        thread::spawn(move || {
            for line in received {
                if stdin.write_all(line.as_bytes()).is_err() || stdin.flush().is_err() {
                    break;
                }
            }
        });
    }

    fn held(&self, hold: &ManualHold, timed: bool) {
        self.held.store(true, Ordering::SeqCst);
        self.send(&Message::Held {
            hold: hold.clone(),
            restore_previous: self.restore_previous.load(Ordering::SeqCst),
            timed,
        });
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
        self.send(&Message::Released);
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

    /// Takes the control lock and sees that one helper runs. Blocks.
    pub(crate) fn control_begins(&mut self) -> Result<(), &'static str> {
        if self.lock.is_none() {
            let claimed = instance::claim_control(&self.folder).map_err(|_| NOT_STARTED)?;
            self.lock = Some(claimed.ok_or(GIVING_BACK)?);
        }
        let running = self.helper.as_mut();
        if running.is_some_and(|helper| matches!(helper.try_wait(), Ok(None))) {
            return Ok(());
        }
        let mut command = clean_command(&self.program);
        command
            .args(&self.arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut helper = command.spawn().map_err(|_| NOT_STARTED)?;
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
        std::fs::remove_dir_all(&alone.folder)?;
        Ok(())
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

        watch.holding(&hold);
        guardian.control_ended();
        assert!(guardian.lock.is_some());
        watch.released();
        guardian.control_ended();

        assert!(guardian.lock.is_none());
        let said: Vec<String> = received.try_iter().collect();
        assert_eq!(said, ["hold 160 - 0 \n", "released\n"]);
        std::fs::remove_dir_all(&guardian.folder)?;
        Ok(())
    }
}
