//! Writes go to a scripted stand-in for `alienfan-cli`. No program is started.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use alien_core::Percent;

mod boost_record;
mod cpu_boost;
mod cpu_boost_locks;
mod disable;
mod full_gaming;
mod g_mode;
mod loop_runner;
mod loop_step;
mod remembered;
mod sleep_way_back;
mod watch;
mod writes;

use super::*;
use crate::{CliBackend, MockBackend, ProcessError, ProcessOutput};

/// Power mode codes by index, as the stand-in machine holds them.
const MODES: [u8; 3] = [0, 0xa0, 0xa1];
const G_MODE: u8 = 0xab;

#[derive(Default)]
struct Machine {
    mode: u8,
    boost: [u32; 2],
    tcc: u8,
    xmp: u8,
    stage: usize,
    refuses_power: bool,
    /// The next write lands or not, and then reports a timeout.
    times_out: Option<bool>,
    busy_once: bool,
    stays_busy: bool,
    /// How long a read of the state takes.
    read_delay: Duration,
    tool_missing: bool,
    /// Another program sets this mode right after that argument is written.
    interference: Option<(&'static str, u8)>,
    /// The banner lists no G-mode, TCC or XMP.
    bare: bool,
    /// G-mode cannot be turned off.
    g_mode_stays_on: bool,
    /// Reads of the power mode that fail once G-mode is turned off.
    blind_after_g_mode_off: u8,
    /// `setpower` ends in G-mode.
    power_lands_in_g_mode: bool,
    /// One per sensor. -1 is a failed read.
    temperatures: Vec<i16>,
    /// Fan boost writes are accepted and change nothing.
    ignores_boost: bool,
    panics_after_a_boost_write: bool,
    /// Reads of the power mode that fail once manual mode is entered.
    blind_after_unlock: u8,
    blind: u8,
    /// This many of the next state reads panic.
    read_panics: u8,
    panics_after_unlock: bool,
    /// Announces a sleep while the run with this number (from 1) is going.
    sleep_during_run: Option<(usize, Arc<CoolingControl>)>,
    /// Every run of the tool, as its arguments.
    launches: Vec<String>,
    writes: Vec<String>,
}

impl Machine {
    fn write(&mut self, argument: &str) -> String {
        let (command, value) = argument.split_once('=').unwrap_or((argument, ""));
        let number: usize = value.parse().unwrap_or_default();
        match command {
            "unlock" => {
                self.mode = 0;
                self.blind = self.blind_after_unlock;
                if std::mem::take(&mut self.panics_after_unlock) {
                    self.read_panics = 1;
                }
            }
            "setpower" if self.refuses_power => return "Power mode error.".to_owned(),
            "setpower" => {
                self.mode = MODES.get(number).copied().unwrap_or_default();
                if self.power_lands_in_g_mode {
                    self.mode = G_MODE;
                }
                return format!("Power mode set to Some (name) ({:x})", self.mode);
            }
            "setgmode" if number == 1 => self.mode = G_MODE,
            "setgmode" if self.g_mode_stays_on => {}
            "setgmode" => {
                self.mode = MODES.get(self.stage).copied().unwrap_or_default();
                self.blind = self.blind_after_g_mode_off;
            }
            "setfans" if self.ignores_boost => {}
            "setfans" => {
                if std::mem::take(&mut self.panics_after_a_boost_write) {
                    self.read_panics = 1;
                }
                for (fan, boost) in self.boost.iter_mut().zip(value.split(',')) {
                    *fan = boost.parse().unwrap_or_default();
                }
            }
            "settcc" if number < 85 => {
                return "Incorrect TCC value - should be in [85..100]".to_owned();
            }
            "settcc" => self.tcc = u8::try_from(number).unwrap_or_default(),
            "setxmp" => return "XMP switch locked".to_owned(),
            _ => {}
        }
        String::new()
    }

    fn snapshot(&mut self) -> String {
        let [cpu, gpu] = self.boost;
        let sensors: String = self
            .temperatures
            .iter()
            .enumerate()
            .map(|(index, degrees)| format!("Sensor {index}: {degrees}\n"))
            .collect();
        let mode = if self.blind > 0 {
            self.blind -= 1;
            "Power mode error.".to_owned()
        } else {
            format!("Power mode: Some ({:x})", self.mode)
        };
        format!(
            "Fan CPU 0 RPM: 2000\nFan GPU 1 RPM: 2000\n\
             Fan CPU 0 Max. RPM: 5000\nFan GPU 1 Max. RPM: 5000\n\
             Fan CPU 0 boost: {cpu}\nFan GPU 1 boost: {gpu}\n\
             Fan CPU 0 boost: {cpu}\nFan GPU 1 boost: {gpu}\n\
             {sensors}{mode}\nG-mode is {}\n\
             Current TCC is {} (max 100)\nCurrent XMP profile is {}\n",
            if self.mode == G_MODE { "On" } else { "Off" },
            self.tcc,
            self.xmp,
        )
    }

    fn run(&mut self, args: &[&str]) -> Result<ProcessOutput, ProcessError> {
        self.launches.push(args.join(" "));
        if let Some((run, control)) = &self.sleep_during_run
            && *run == self.launches.len()
        {
            control.sleep_is_coming();
        }
        if self.tool_missing {
            return Err(ProcessError::Spawn {
                program: "fan".into(),
                source: std::io::ErrorKind::NotFound.into(),
            });
        }
        if std::mem::take(&mut self.busy_once) || self.stays_busy {
            return Err(ProcessError::StillRunning);
        }
        let features = if self.bare { "" } else { ", G-Mode, TCC, XMP" };
        let mut text = format!(
            "Supported hardware (1) detected, 2 fans, {} sensors, 3 power states{features}.\n",
            self.temperatures.len()
        );
        match args {
            [] => {}
            [argument] => {
                self.writes.push((*argument).to_owned());
                match self.times_out.take() {
                    Some(lands) => {
                        if lands {
                            self.write(argument);
                        }
                        return Err(ProcessError::Timeout(Duration::from_secs(1)));
                    }
                    None => text += &self.write(argument),
                }
                if let Some((trigger, mode)) = self.interference
                    && trigger == *argument
                {
                    self.mode = mode;
                }
            }
            _ => {
                std::thread::sleep(self.read_delay);
                if self.read_panics > 0 {
                    self.read_panics -= 1;
                    panic!("scripted panic");
                }
                text += &self.snapshot();
            }
        }
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: text.into_bytes(),
            stderr: Vec::new(),
        })
    }
}

struct Rig {
    machine: Arc<Mutex<Machine>>,
    backend: Arc<CliBackend>,
    control: Arc<CoolingControl>,
    plans: Arc<Mutex<cpu_boost::Plans>>,
}

/// A machine in the first BIOS mode.
fn rig(change: impl FnOnce(&mut Machine)) -> Rig {
    let mut machine = Machine {
        mode: 0xa0,
        tcc: 100,
        stage: 1,
        ..Machine::default()
    };
    change(&mut machine);
    let stage: fn() -> u8 = match machine.stage {
        0 => || 0,
        1 => || 1,
        2 => || 2,
        _ => || 9,
    };
    let machine = Arc::new(Mutex::new(machine));
    let shared = Arc::clone(&machine);
    let run_fan = move |_: &Path, args: &[&str]| {
        let mut machine = shared.lock().unwrap_or_else(PoisonError::into_inner);
        machine.run(args)
    };
    let run_rgb = |_: &Path, _: &[&str]| Err(ProcessError::StillRunning);
    let plans = Arc::default();
    let mut backend = CliBackend::with_runners(
        "fan".into(),
        "rgb".into(),
        Box::new(run_fan),
        Box::new(run_rgb),
        || false,
        cpu_boost::power_cfg(Arc::clone(&plans)),
    );
    backend.stored_power_stage = stage;
    backend.system_model = || Some("Test model".to_owned());
    backend.bios_version = || Some("1.0".to_owned());
    let backend = Arc::new(backend);
    let control = Arc::new(CoolingControl::new(backend.clone()));
    Rig {
        machine,
        backend,
        control,
        plans,
    }
}

impl Rig {
    fn machine(&self) -> std::sync::MutexGuard<'_, Machine> {
        self.machine.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn writes(&self) -> Vec<String> {
        self.machine().writes.clone()
    }

    /// Enables control, picks the second BIOS mode and enters manual mode.
    fn in_manual_mode(&self) -> Result<CoolingPermit, BackendError> {
        let (permit, _) = self.control.enable(false)?;
        self.control.set_power_mode(&permit, 2)?;
        self.control.set_manual_mode(&permit)?;
        Ok(permit)
    }
}

fn boosts(values: [u8; 2]) -> Vec<Percent> {
    values
        .iter()
        .filter_map(|&value| Percent::new(value).ok())
        .collect()
}

/// Lets the tests that return a `BackendError` use `?` on `enable`.
impl From<EnableError> for BackendError {
    fn from(error: EnableError) -> Self {
        match error {
            EnableError::Backend(error) => error,
            EnableError::LoopRunning => Self::Busy,
        }
    }
}

type TestResult = Result<(), Box<dyn std::error::Error>>;
