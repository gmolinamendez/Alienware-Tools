//! The helper's end: waits, and leaves manual mode only if the app dies or its
//! fan loop falls silent while holding it. It stays until the app's pipe
//! closes, so one that acted on a hang watches again.

use std::io::{BufRead as _, IsTerminal as _, Read as _, Write as _};
use std::path::Path;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use alien_backend::{
    CoolingControl, DisableError, GivenBack, ManualHold, MockBackend, ThermalWriter,
};

use super::wire::{self, Message, READY};
use crate::backend::hardware;
use crate::service::instance::{self, once_free};
use crate::service::options::Tools;
use crate::service::timing::TOOL_TIMEOUT;

const TICK: Duration = Duration::from_secs(1);
/// A fan loop step takes at most a few tool timeouts, well under this.
const SILENCE_LIMIT: Duration = Duration::from_secs(30);
/// A tick this late means the computer slept, not that the app hangs.
const SLEPT: Duration = Duration::from_secs(5);
const TRIES: u32 = 3;
const LINE_LIMIT: u64 = 1024;

/// For tests of the real process: heeded only on the mock backend.
const TEST_SILENCE: &str = "ALIEN_HELPER_SILENCE_MS";
const TEST_PAUSE: &str = "ALIEN_HELPER_PAUSE_MS";

#[derive(Debug)]
struct Watching {
    held: Option<(ManualHold, bool, bool)>,
    silence: Duration,
    silence_limit: Duration,
}

impl Default for Watching {
    fn default() -> Self {
        Self {
            held: None,
            silence: Duration::ZERO,
            silence_limit: SILENCE_LIMIT,
        }
    }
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
        timed && self.silence >= self.silence_limit
    }

    /// Acted on a hang: not again until the app speaks. What was held is kept,
    /// since a tool run it left behind may set manual mode after all.
    fn stand_down(&mut self) {
        if let Some((_, _, timed)) = &mut self.held {
            *timed = false;
        }
    }

    /// The way back did not work: a hung app gets another after the same wait.
    fn try_later(&mut self) {
        self.silence = Duration::ZERO;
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
    let mock = tools.is_none();
    let test_time = |name| {
        let set = mock.then(|| std::env::var(name).ok()).flatten();
        set.and_then(|millis| millis.parse().ok())
            .map(Duration::from_millis)
    };
    let pause = test_time(TEST_PAUSE).unwrap_or_default();
    let mut watching = Watching {
        silence_limit: test_time(TEST_SILENCE).unwrap_or(SILENCE_LIMIT),
        ..Watching::default()
    };
    let backend: Arc<dyn ThermalWriter> = match tools {
        Some(tools) => Arc::new(hardware(tools)),
        None => Arc::new(MockBackend::default()),
    };
    let lines = read_input();
    eprintln!("Watching with {}", folder.display());
    // Fails only if the app is gone, which the pipe says too.
    let _ = writeln!(std::io::stdout(), "{READY}");
    let helper = Helper {
        backend,
        folder,
        lines,
        pause,
    };
    while helper.act_on(follow(&helper.lines, &mut watching), &mut watching) {}
    ExitCode::SUCCESS
}

struct Helper<'a> {
    backend: Arc<dyn ThermalWriter>,
    folder: &'a Path,
    lines: Receiver<String>,
    pause: Duration,
}

impl Helper<'_> {
    /// Whether there is still an app to watch.
    fn act_on(&self, ended: Ended, watching: &mut Watching) -> bool {
        if watching.held.is_none() {
            eprintln!("Nothing held. Nothing written.");
            return false;
        }
        // Held until the fans are given back, so no copy turns control on.
        let work = once_free(|| instance::claim_work(self.folder), thread::sleep);
        if matches!(work, Ok(None)) {
            eprintln!("Another helper is at work. Nothing written.");
            watching.try_later();
            return ended == Ended::AppHung;
        }
        // The app may have spoken or died while that was awaited.
        let app_gone = match self.lines.try_recv() {
            Ok(line) => {
                if let Some(message) = wire::read(&line) {
                    watching.heard(message);
                }
                return true;
            }
            Err(TryRecvError::Disconnected) => true,
            Err(TryRecvError::Empty) => ended == Ended::AppGone,
        };
        if self.give_back(app_gone, watching) {
            watching.stand_down();
        } else {
            watching.try_later();
        }
        !app_gone
    }

    /// Whether nothing is left to try.
    fn give_back(&self, app_gone: bool, watching: &Watching) -> bool {
        let Some((hold, restore_previous, _)) = &watching.held else {
            return true;
        };
        // A hung app holds the lock itself. After a death, another holder is a
        // new copy with control on: it is its turn.
        let claim = || instance::claim_control(self.folder);
        let lock = app_gone.then(|| once_free(claim, thread::sleep));
        if matches!(lock, Some(Ok(None))) {
            eprintln!("Another copy has control. Nothing written.");
            return true;
        }
        thread::sleep(self.pause);
        let control = CoolingControl::new(Arc::clone(&self.backend));
        let attempt = || control.give_back(hold, *restore_previous);
        let given = see_through(attempt, app_gone, thread::sleep);
        eprintln!("Gave back: {given:?}");
        !failed(&given)
    }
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

/// Whether the machine could not be read or stayed in manual mode.
fn failed(given: &GivenBack) -> bool {
    matches!(
        given,
        GivenBack::Unreadable
            | GivenBack::Restored(Err(
                DisableError::StillInManualMode { .. } | DisableError::Incomplete { .. }
            ))
    )
}

/// Tries again while the machine cannot be read or stays in manual mode.
fn tried(attempt: &mut impl FnMut() -> GivenBack, pause: &mut impl FnMut(Duration)) -> GivenBack {
    let mut given = attempt();
    for _ in 1..TRIES {
        if !failed(&given) {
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
    fn a_hang_is_acted_on_once_and_the_app_s_next_word_is_watched_again() {
        let mut watching = Watching::default();
        watching.heard(held(true));
        assert!(hangs(&mut watching, 30));

        watching.stand_down();
        assert!(!hangs(&mut watching, 100));
        assert!(watching.held.is_some());

        watching.heard(held(true));
        assert!(hangs(&mut watching, 30));
    }

    #[test]
    fn a_way_back_that_failed_is_tried_again_after_the_same_wait() {
        let mut watching = Watching::default();
        watching.heard(held(true));
        assert!(hangs(&mut watching, 30));

        watching.try_later();

        assert!(!hangs(&mut watching, 29));
        assert!(hangs(&mut watching, 1));
        assert!(failed(&GivenBack::Unreadable));
        assert!(!failed(&GivenBack::NotManual));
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
