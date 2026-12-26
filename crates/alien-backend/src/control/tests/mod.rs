//! Writes go to a scripted stand-in for `alienfan-cli`. No program is started.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use alien_core::Percent;

mod disable;
mod g_mode;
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
    /// Another program sets this mode right after that argument is written.
    interference: Option<(&'static str, u8)>,
    /// The banner lists no G-mode, TCC or XMP.
    bare: bool,
    /// `setpower` ends in G-mode.
    power_lands_in_g_mode: bool,
    writes: Vec<String>,
}

impl Machine {
    fn write(&mut self, argument: &str) -> String {
        let (command, value) = argument.split_once('=').unwrap_or((argument, ""));
        let number: usize = value.parse().unwrap_or_default();
        match command {
            "unlock" => self.mode = 0,
            "setpower" if self.refuses_power => return "Power mode error.".to_owned(),
            "setpower" => {
                self.mode = MODES.get(number).copied().unwrap_or_default();
                if self.power_lands_in_g_mode {
                    self.mode = G_MODE;
                }
                return format!("Power mode set to Some (name) ({:x})", self.mode);
            }
            "setgmode" if number == 1 => self.mode = G_MODE,
            "setgmode" => self.mode = MODES.get(self.stage).copied().unwrap_or_default(),
            "setfans" => {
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

    fn snapshot(&self) -> String {
        let [cpu, gpu] = self.boost;
        format!(
            "Fan CPU 0 RPM: 2000\nFan GPU 1 RPM: 2000\n\
             Fan CPU 0 Max. RPM: 5000\nFan GPU 1 Max. RPM: 5000\n\
             Fan CPU 0 boost: {cpu}\nFan GPU 1 boost: {gpu}\n\
             Fan CPU 0 boost: {cpu}\nFan GPU 1 boost: {gpu}\n\
             Power mode: Some ({:x})\nG-mode is {}\n\
             Current TCC is {} (max 100)\nCurrent XMP profile is {}\n",
            self.mode,
            if self.mode == G_MODE { "On" } else { "Off" },
            self.tcc,
            self.xmp,
        )
    }

    fn run(&mut self, args: &[&str]) -> Result<ProcessOutput, ProcessError> {
        if std::mem::take(&mut self.busy_once) {
            return Err(ProcessError::StillRunning);
        }
        let features = if self.bare { "" } else { ", G-Mode, TCC, XMP" };
        let mut text = format!(
            "Supported hardware (1) detected, 2 fans, 0 sensors, 3 power states{features}.\n"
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
            _ => text += &self.snapshot(),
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
    control: CoolingControl,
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
    let mut backend = CliBackend::with_runners(
        "fan".into(),
        "rgb".into(),
        Box::new(run_fan),
        Box::new(run_rgb),
        || false,
    );
    backend.stored_power_stage = stage;
    let backend = Arc::new(backend);
    let control = CoolingControl::new(backend.clone());
    Rig {
        machine,
        backend,
        control,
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

type TestResult = Result<(), Box<dyn std::error::Error>>;
