//! The helper's end: waits, and leaves manual mode only if the app dies or its
//! fan loop falls silent while holding it.

use std::io::{BufRead as _, IsTerminal as _, Read as _};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use alien_backend::{
    CoolingControl, DisableError, GivenBack, ManualHold, MockBackend, ThermalWriter,
};

use super::wire::{self, Message};
use crate::backend::hardware;
use crate::service::control::other_apps;
use crate::service::instance;
use crate::service::options::Tools;
use crate::service::processes;

const TICK: Duration = Duration::from_secs(1);
/// A fan loop step takes at most a few tool timeouts, well under this.
const SILENCE_LIMIT: Duration = Duration::from_secs(30);
/// A tick this late means the computer slept, not that the app hangs.
const SLEPT: Duration = Duration::from_secs(5);
const TRIES: u32 = 3;
const LINE_LIMIT: u64 = 1024;

#[derive(Debug, Default)]
struct Watching {
    held: Option<(ManualHold, bool, bool)>,
    silence: Duration,
}

impl Watching {
    fn heard(&mut self, message: Message) {
        self.silence = Duration::ZERO;
        self.held = match message {
            Message::Held {
                hold,
                restore_previous,
                timed,
            } => Some((hold, restore_previous, timed)),
            Message::Released => None,
        };
    }

    /// Whether the app has been silent too long while at work in manual mode.
    fn hung_after(&mut self, waited: Duration) -> bool {
        if waited > SLEPT {
            self.silence = Duration::ZERO;
        } else {
            self.silence += waited;
        }
        let timed = self.held.as_ref().is_some_and(|&(_, _, timed)| timed);
        timed && self.silence >= SILENCE_LIMIT
    }
}

/// Why the helper stops watching.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ended {
    /// The pipe closed.
    AppGone,
    AppHung,
}

fn follow(lines: &Receiver<String>, watching: &mut Watching) -> Ended {
    let mut last = Instant::now();
    loop {
        let line = lines.recv_timeout(TICK);
        let waited = last.elapsed();
        last = Instant::now();
        match line {
            Ok(line) => {
                if let Some(message) = wire::read(&line) {
                    watching.heard(message);
                    continue;
                }
            }
            Err(RecvTimeoutError::Disconnected) => return Ended::AppGone,
            Err(RecvTimeoutError::Timeout) => {}
        }
        if watching.hung_after(waited) {
            return Ended::AppHung;
        }
    }
}

/// Lines from standard input. A line over the limit arrives in pieces, which
/// read as nothing.
fn read_input() -> Receiver<String> {
    let (lines, received) = mpsc::channel();
    thread::spawn(move || {
        let mut input = std::io::stdin().lock();
        loop {
            let mut line = String::new();
            match input.by_ref().take(LINE_LIMIT).read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) if lines.send(line).is_err() => break,
                Ok(_) => {}
            }
        }
    });
    received
}

/// The whole run of the helper. Without `tools` it works on the mock.
pub(crate) fn watch(tools: Option<Tools>, folder: Option<&Path>) -> ExitCode {
    let Some(folder) = folder.filter(|_| !std::io::stdin().is_terminal()) else {
        eprintln!("The helper is started by the app, with a pipe.");
        return ExitCode::FAILURE;
    };
    let real = tools.is_some();
    let backend: Arc<dyn ThermalWriter> = match tools {
        Some(tools) => Arc::new(hardware(tools)),
        None => Arc::new(MockBackend::default()),
    };
    let lines = read_input();
    let mut watching = Watching::default();
    let ended = follow(&lines, &mut watching);
    let Some((hold, restore_previous, _)) = watching.held else {
        eprintln!("Nothing held. Nothing written.");
        return ExitCode::SUCCESS;
    };
    // A hung app holds the lock itself and will not write. After a death,
    // another holder is a new copy with control on: it is its turn.
    let lock = instance::claim_control(folder);
    if ended == Ended::AppGone && !matches!(lock, Ok(Some(_))) {
        eprintln!("Another copy has control. Nothing written.");
        return ExitCode::SUCCESS;
    }
    let listed = if real {
        processes::of_this_computer()()
    } else {
        Vec::new()
    };
    if other_apps::old_fan_app_runs(&listed) {
        eprintln!("An old fan app runs. Nothing written.");
        return ExitCode::SUCCESS;
    }
    let control = CoolingControl::new(backend);
    let given = give_back(&control, &hold, restore_previous);
    eprintln!("Gave back: {given:?}");
    drop(lock);
    ExitCode::SUCCESS
}

fn give_back(control: &CoolingControl, hold: &ManualHold, restore_previous: bool) -> GivenBack {
    let mut given = control.give_back(hold, restore_previous);
    for _ in 1..TRIES {
        let failed = matches!(
            given,
            GivenBack::Unreadable
                | GivenBack::Restored(Err(
                    DisableError::StillInManualMode { .. } | DisableError::Incomplete { .. }
                ))
        );
        if !failed {
            break;
        }
        thread::sleep(TICK);
        given = control.give_back(hold, restore_previous);
    }
    given
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(timed: bool) -> Message {
        Message::Held {
            hold: ManualHold {
                previous: 160,
                return_mode: Some(160),
                codes: [(1, 160)].into(),
            },
            restore_previous: true,
            timed,
        }
    }

    /// Whether `seconds` of ticks with nothing heard count as a hang.
    fn hangs(watching: &mut Watching, seconds: u32) -> bool {
        (0..seconds).any(|_| watching.hung_after(TICK))
    }

    #[test]
    fn only_silence_while_at_work_in_manual_mode_is_a_hang() {
        let mut watching = Watching::default();
        assert!(!hangs(&mut watching, 100));

        watching.heard(held(true));
        assert!(!hangs(&mut watching, 29));
        watching.heard(held(true));
        assert!(!hangs(&mut watching, 29));
        assert!(hangs(&mut watching, 1));

        watching.heard(held(false));
        assert!(!hangs(&mut watching, 100));
        watching.heard(held(true));
        watching.heard(Message::Released);
        assert!(!hangs(&mut watching, 100));
    }

    #[test]
    fn a_sleep_starts_the_count_again() {
        let mut watching = Watching::default();
        watching.heard(held(true));
        assert!(!hangs(&mut watching, 29));

        assert!(!watching.hung_after(Duration::from_secs(3600)));

        assert!(!hangs(&mut watching, 29));
        assert!(hangs(&mut watching, 1));
    }

    #[test]
    fn a_closed_pipe_ends_the_watch_with_what_was_held() {
        let (lines, received) = mpsc::channel();
        for line in ["nonsense\n".to_owned(), wire::write(&held(true))] {
            assert!(lines.send(line).is_ok());
        }
        drop(lines);
        let mut watching = Watching::default();

        assert_eq!(follow(&received, &mut watching), Ended::AppGone);
        assert!(watching.held.is_some());
    }
}
