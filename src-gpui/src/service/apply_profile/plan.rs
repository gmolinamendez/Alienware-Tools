//! What using a profile would write, worked out before anything is.

use alien_core::{CoolingChoice, FanSettings, PowerMode, SavedCurve, ThermalSnapshot, flat_out};

use super::{Forecast, PartForecast, PartResult};
use crate::components::power_mode::PowerModeOption;
use crate::components::simple_choices::{BALANCED, QUIET, absent_mode};
use crate::service::{Phase, Service};

pub const NOT_LEARNED: &str =
    "Not known yet. In Custom on the Fans page, use each power mode once.";
const KEEPS_G_MODE: &str =
    "This profile keeps G-Mode as its power mode. Choose Full Gaming or another mode for it.";
const KEEPS_MANUAL: &str =
    "This profile keeps manual fan mode, which a profile cannot set. Choose another mode.";
pub const NO_WAY_BACK: &str = "First apply a power mode in Custom, so there is one to go back to.";
const NO_READING: &str = "No temperature sensor has a reading.";
const MODE_REPLACED: &str = "G-Mode takes the place of the power mode.";
const FULL_GAMING_BOOST: &str = "CPU boost when plugged in: Aggressive.";
const CHOOSE_COOLING: &str = "Choose how this profile cools first.";
const BATTERY_NOT_USED: &str = " The mode on battery is not used yet.";

/// The power mode part.
#[derive(Debug)]
pub(super) enum Mode {
    /// The power state to switch to, and the line that says so.
    Set(usize, String),
    Skip(String),
    Nothing,
}

impl Mode {
    pub(super) fn index(&self) -> Option<usize> {
        match self {
            Self::Set(index, _) => Some(*index),
            _ => None,
        }
    }

    pub(super) fn result_without_write(&self) -> PartResult {
        match self {
            Self::Skip(why) => PartResult::Skipped(why.clone()),
            _ => PartResult::Nothing,
        }
    }
}

/// The fans part.
#[derive(Debug)]
pub(super) enum Fans {
    /// Changing the power mode stops the curves that run.
    Stop,
    Start(Vec<SavedCurve>, &'static str),
    /// G-Mode runs the fans, and the CPU boost mode is raised.
    FullGaming,
    Skip(String),
    Nothing,
}

impl Fans {
    pub(super) fn result_without_write(&self) -> PartResult {
        match self {
            Self::Skip(why) => PartResult::Skipped(why.clone()),
            _ => PartResult::Nothing,
        }
    }
}

#[derive(Debug)]
pub(super) struct Steps {
    pub(super) mode: Mode,
    pub(super) fans: Fans,
}

impl Steps {
    pub(super) fn forecast(self) -> Forecast {
        Forecast {
            cpu_boost: match self.fans {
                Fans::FullGaming => PartForecast::Write(FULL_GAMING_BOOST.to_owned()),
                _ => PartForecast::Nothing,
            },
            power_mode: match self.mode {
                Mode::Set(_, line) => PartForecast::Write(line),
                Mode::Skip(why) => PartForecast::Skip(why),
                Mode::Nothing => PartForecast::Nothing,
            },
            fans: match self.fans {
                Fans::Stop => PartForecast::Write("The fan curves stop.".to_owned()),
                Fans::Start(_, line) => PartForecast::Write(line.to_owned()),
                Fans::FullGaming => PartForecast::Write("G-Mode turns on.".to_owned()),
                Fans::Skip(why) => PartForecast::Skip(why),
                Fans::Nothing => PartForecast::Nothing,
            },
        }
    }
}

impl Service {
    /// `Err` if nothing at all can be written now.
    pub(super) fn profile_steps(&self, name: &str) -> Result<Steps, String> {
        let settings = self.usable_profile(name)?;
        let (count, snapshot) = self.usable_computer()?;
        let cooling = settings.cooling().ok_or(CHOOSE_COOLING)?;
        let ac = settings.power_modes().map(|modes| modes.ac);
        let battery = settings.power_modes().and_then(|modes| modes.battery);
        let mode_to = |code: u8, label: &str| {
            let state = (1..count).find(|&index| self.control.mode_code(index) == Some(code));
            let unused = battery.map_or("", |_| BATTERY_NOT_USED);
            // No use of the power modes can teach these two.
            let why = match code {
                PowerMode::G_MODE_RAW => KEEPS_G_MODE,
                PowerMode::MANUAL_RAW => KEEPS_MANUAL,
                _ => {
                    let learned: Vec<_> = (1..count)
                        .map(|index| self.control.mode_code(index))
                        .collect();
                    absent_mode(code, &learned).unwrap_or(NOT_LEARNED)
                }
            };
            state.map_or_else(
                || Mode::Skip(why.to_owned()),
                |index| Mode::Set(index, format!("Power mode: {label}.{unused}")),
            )
        };
        let own = || {
            ac.map_or(Mode::Nothing, |code| {
                mode_to(code, &PowerModeOption::from_raw(code).plain_name)
            })
        };
        let stop = if self.control.curves_running() {
            Fans::Stop
        } else {
            Fans::Nothing
        };
        // Any other choice leaves G-Mode first, which the line says.
        let (mode, fans) = match cooling {
            CoolingChoice::Quiet => (mode_to(QUIET, "Quiet"), stop),
            CoolingChoice::Balanced => (mode_to(BALANCED, "Balanced"), stop),
            CoolingChoice::Maximum => (own(), maximum(snapshot)),
            CoolingChoice::Custom => (own(), self.custom(&settings, snapshot)),
            CoolingChoice::FullGaming => return self.full_gaming_steps(),
        };
        // Curves need a normal mode to go back to, from before or from now.
        let way_back = mode.index().is_some() || self.way_back_known();
        let fans = match fans {
            Fans::Start(..) if !way_back => Fans::Skip(NO_WAY_BACK.to_owned()),
            // The curves stay if the mode cannot be changed.
            Fans::Stop if mode.index().is_none() => Fans::Nothing,
            // Changing the mode ends the running curves all the same.
            Fans::Skip(why) if mode.index().is_some() && self.control.curves_running() => {
                Fans::Skip(format!(
                    "The running curves stop, and the new ones do not start. {why}"
                ))
            }
            other => other,
        };
        let mode = match mode {
            Mode::Set(index, line) if snapshot.g_mode == Some(true) => {
                Mode::Set(index, format!("G-Mode turns off first. {line}"))
            }
            other => other,
        };
        match (&mode, &fans) {
            (Mode::Skip(why), _) if !matches!(fans, Fans::Start(..)) => Err(why.clone()),
            (Mode::Nothing, Fans::Skip(why)) => Err(why.clone()),
            _ => Ok(Steps { mode, fans }),
        }
    }

    fn full_gaming_steps(&self) -> Result<Steps, String> {
        if let Some(why) = self.full_gaming_refusal() {
            return Err(why.to_owned());
        }
        Ok(Steps {
            mode: Mode::Skip(MODE_REPLACED.to_owned()),
            fans: Fans::FullGaming,
        })
    }

    /// The profile's cooling, or the shared one if it has none of its own.
    fn usable_profile(&self, name: &str) -> Result<FanSettings, String> {
        if self.config.loading() {
            return Err("The settings are still loading.".to_owned());
        }
        if self.config.load_problem().is_some() {
            return Err("The settings file cannot be used.".to_owned());
        }
        let config = self.config.config();
        let profile = config.profiles.list().iter().find(|one| one.name == name);
        let profile = profile.ok_or("There is no profile of that name.")?;
        Ok(profile.fans.as_ref().unwrap_or(&config.shared_fans).clone())
    }

    /// The number of power states and the latest reading.
    fn usable_computer(&self) -> Result<(usize, &ThermalSnapshot), String> {
        let problem = match self.control.phase() {
            Phase::Starting | Phase::Stopping => Some("Control is changing. Wait a moment."),
            Phase::StuckInManual { .. } => Some("First turn manual fan mode off."),
            Phase::On | Phase::Off if self.control.in_flight() => {
                Some("Wait until the change now being written is done.")
            }
            Phase::On | Phase::Off => None,
        };
        if let Some(problem) = problem {
            return Err(problem.to_owned());
        }
        if self.full_gaming_running() {
            return Err("Wait until Full Gaming is on.".to_owned());
        }
        if !self.driver.available() {
            return Err("Cooling control is not available.".to_owned());
        }
        let capabilities = self.telemetry.capabilities();
        let read = capabilities.zip(self.telemetry.snapshot());
        let (capabilities, snapshot) = read.ok_or("The computer has not been read yet.")?;
        if capabilities.fan_count == 0 {
            return Err("No supported fan hardware.".to_owned());
        }
        Ok((capabilities.power_state_count, snapshot))
    }

    /// The settings' own curves, else the shared ones, each on the sensor of
    /// its name.
    fn custom(&self, settings: &FanSettings, snapshot: &ThermalSnapshot) -> Fans {
        let own = settings.curves();
        let curves = if own.is_empty() {
            self.config.config().shared_fans.curves()
        } else {
            own
        };
        let placed = place(curves, snapshot);
        match crate::service::control::curve_refusal(&placed, snapshot) {
            Some(refusal) => Fans::Skip(refusal.to_string()),
            None => Fans::Start(placed, "The saved fan curves start."),
        }
    }
}

/// Each curve on the sensor of its name, by the rule of the Fans page: those
/// still in their place go first, and a moved one cannot take that place.
fn place(curves: &[SavedCurve], snapshot: &ThermalSnapshot) -> Vec<SavedCurve> {
    let position = |saved: &SavedCurve| saved.position_in(&snapshot.temperatures);
    let moved = |saved: &&SavedCurve| position(saved) != Some(saved.sensor);
    let mut placed: Vec<SavedCurve> = Vec::new();
    let in_place = curves.iter().filter(|saved| !moved(saved));
    for saved in in_place.chain(curves.iter().filter(moved)) {
        // One that is nowhere keeps its place, and the plan refuses it.
        let sensor = position(saved).unwrap_or(saved.sensor);
        let taken = |other: &SavedCurve| (other.fan, other.sensor) == (saved.fan, sensor);
        if !placed.iter().any(taken) {
            placed.push(SavedCurve {
                sensor,
                ..saved.clone()
            });
        }
    }
    placed
}

fn maximum(snapshot: &ThermalSnapshot) -> Fans {
    flat_out(snapshot.fans.len(), &snapshot.temperatures).map_or_else(
        || Fans::Skip(NO_READING.to_owned()),
        |curves| Fans::Start(curves, "Every fan runs at 100 %."),
    )
}
