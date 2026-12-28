//! The helper's end: waits, and leaves manual mode only if the app dies or its
//! fan loop falls silent while holding it.

use std::io::{BufRead as _, IsTerminal as _, Read as _, Write as _};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use alien_backend::{
    CoolingControl, DisableError, GivenBack, ManualHold, MockBackend, ThermalWriter,
};
use alien_store::FolderError;

use super::wire::{self, Message, READY};
use crate::backend::hardware;
use crate::service::instance::{self, ControlLock};
use crate::service::options::Tools;
use crate::service::timing::TOOL_TIMEOUT;

const TICK: Duration = Duration::from_secs(1);
/// A fan loop step takes at most a few tool timeouts, well under this.
const SILENCE_LIMIT: Duration = Duration::from_secs(30);
/// A tick this late means the computer slept, not that the app hangs.
const SLEPT: Duration = Duration::from_secs(5);
const TRIES: u32 = 3;
/// Windows may let a dead process's locks go a moment after its pipe.
const LOCK_TRIES: u32 = 50;
const LOCK_PAUSE: Duration = Duration::from_millis(100);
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
    let backend: Arc<dyn ThermalWriter> = match tools {
        Some(tools) => Arc::new(hardware(tools)),
        None => Arc::new(MockBackend::default()),
    };
    let lines = read_input();
    eprintln!("Watching with {}", folder.display());
    // Fails only if the app is gone, which the pipe says too.
    let _ = writeln!(std::io::stdout(), "{READY}");
    let mut watching = Watching::default();
    let ended = follow(&lines, &mut watching);
    let Some((hold, restore_previous, _)) = watching.held else {
        eprintln!("Nothing held. Nothing written.");
        return ExitCode::SUCCESS;
    };
    let app_gone = ended == Ended::AppGone;
    // A hung app holds the lock itself and will not write. After a death,
    // another holder is a new copy with control on: it is its turn.
    let claim = || instance::claim_control(folder);
    let lock = app_gone.then(|| once_free(claim, thread::sleep));
    if matches!(lock, Some(Ok(None))) {
        eprintln!("Another copy has control. Nothing written.");
        return ExitCode::SUCCESS;
    }
    let control = CoolingControl::new(backend);
    let attempt = || control.give_back(&hold, restore_previous);
    let given = see_through(attempt, app_gone, thread::sleep);
    eprintln!("Gave back: {given:?}");
    drop(lock);
    ExitCode::SUCCESS
}

/// Claims the control lock, waiting a moment for a holder to let go of it.
fn once_free(
    mut claim: impl FnMut() -> Result<Option<ControlLock>, FolderError>,
    mut pause: impl FnMut(Duration),
) -> Result<Option<ControlLock>, FolderError> {
    for _ in 1..LOCK_TRIES {
        match claim() {
            Ok(None) => pause(LOCK_PAUSE),
            claimed => return claimed,
        }
    }
    claim()
}

/// A run of the tool that the app started can outlive it, so after its death a
/// machine not in manual mode is looked at once more when that run is over.
fn see_through(
    mut attempt: impl FnMut() -> GivenBack,
    app_gone: bool,
    mut pause: impl FnMut(Duration),
) -> GivenBack {
    let given = tried(&mut attempt, &mut pause);
    if !app_gone || given != GivenBack::NotManual {
        return given;
    }
    pause(TOOL_TIMEOUT);
    tried(&mut attempt, &mut pause)
}

/// Tries again while the machine cannot be read or stays in manual mode.
fn tried(attempt: &mut impl FnMut() -> GivenBack, pause: &mut impl FnMut(Duration)) -> GivenBack {
    let mut given = attempt();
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
        pause(TICK);
        given = attempt();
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
    fn the_lock_is_waited_for_before_it_counts_as_taken() {
        let mut asked = 0;
        let mut waited = Duration::ZERO;
        let claimed = once_free(
            || {
                asked += 1;
                Ok(None)
            },
            |pause| waited += pause,
        );

        assert!(matches!(claimed, Ok(None)));
        assert_eq!((asked, waited), (LOCK_TRIES, Duration::from_millis(4900)));
    }

    #[test]
    fn after_a_death_a_machine_not_yet_manual_is_looked_at_again() {
        let restored = GivenBack::Restored(Ok(Default::default()));
        for (app_gone, looks) in [(true, 2), (false, 1)] {
            let mut seen = [GivenBack::NotManual, restored.clone()].into_iter();
            let mut left = 2;
            let attempt = || {
                left -= 1;
                seen.next().unwrap_or(GivenBack::Unreadable)
            };

            see_through(attempt, app_gone, |_| {});

            assert_eq!(2 - left, looks, "app gone: {app_gone}");
        }
    }

    #[test]
    fn a_failed_first_read_does_not_skip_the_second_look() {
        let restored = GivenBack::Restored(Ok(Default::default()));
        let mut seen = vec![
            GivenBack::Unreadable,
            GivenBack::NotManual,
            restored.clone(),
        ];
        let mut looks = 0;
        let attempt = || {
            looks += 1;
            seen.remove(0)
        };

        let given = see_through(attempt, true, |_| {});

        assert_eq!((given, looks), (restored, 3));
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
