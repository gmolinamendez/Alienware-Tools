//! Lighting writes through `alienrgb-cli`, one process per command.

use std::sync::{MutexGuard, PoisonError};

use alien_core::{Effect, EffectAction, Rgb};

use super::{CliBackend, LIGHTING_ARGS, read};
use crate::BackendError;
use crate::control::{LightCommand, LightingState, LightingWriter, Steps};

impl LightingWriter for CliBackend {
    fn state_for_write(&self) -> Result<LightingState, BackendError> {
        let _running = self.wait_for_lighting()?;
        let text = read(&*self.run_rgb, &self.rgb_cli, &LIGHTING_ARGS)?;
        Ok(LightingState {
            inventory: self.inventory(&text)?,
            dell_software_loaded: text.lines().any(|line| line.starts_with("Dell API ready")),
        })
    }

    fn send(
        &self,
        command: &LightCommand,
        stopped: &dyn Fn() -> bool,
    ) -> Result<bool, BackendError> {
        let _running = self.wait_for_lighting()?;
        // After the wait: a status read may have held it for a long time.
        if stopped() {
            return Ok(false);
        }
        let arguments = arguments(&command.0);
        let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
        let text = read(&*self.run_rgb, &self.rgb_cli, &arguments)?;
        // The write commands print nothing, so anything between these two
        // lines is a complaint.
        let mut lines = text
            .lines()
            .skip_while(|line| *line != "USB Device selected");
        if lines.nth(1) != Some("Done.") {
            return Err(BackendError::UnexpectedOutput("write not completed"));
        }
        Ok(true)
    }
}

impl CliBackend {
    /// Waits for a running read. Without a listed device `lowlevel` does
    /// nothing, and the commands after it would go to LightFX.
    fn wait_for_lighting(&self) -> Result<MutexGuard<'_, ()>, BackendError> {
        let guard = self.lighting.lock().unwrap_or_else(PoisonError::into_inner);
        if !(self.registry_lists_light_device)() {
            return Err(BackendError::LightingUnavailable);
        }
        Ok(guard)
    }
}

fn arguments(steps: &Steps) -> Vec<String> {
    let mut arguments = vec!["lowlevel".to_owned()];
    match steps {
        Steps::Effects {
            speed,
            length,
            actions,
            lights,
        } => {
            // The first value is divided by 50 into the length, the second is
            // the speed (alienrgb-cli/alienrgb-cli.cpp:94,241-250). Always
            // sent, or the tool's own 5 and 5 would apply.
            let length = u16::from(*length) * 50;
            arguments.push(format!("settempo={length},{speed}"));
            let chain: String = actions.iter().map(action).collect();
            arguments.extend(
                lights
                    .iter()
                    .map(|(device, light)| format!("setaction={device},{light}{chain}")),
            );
        }
        Steps::PowerButton {
            plugged_in,
            on_battery,
            lights,
        } => {
            let colours = format!("{},{}", channels(*plugged_in), channels(*on_battery));
            arguments.extend(
                lights
                    .iter()
                    .map(|(device, light)| format!("setpower={device},{light},{colours}")),
            );
        }
    }
    arguments
}

/// `,name,r,g,b`. The tool reads any unknown name as a static colour.
fn action(action: &EffectAction) -> String {
    let name = match action.effect {
        Effect::Color => "color",
        Effect::Pulse => "pulse",
        Effect::Morph => "morph",
        Effect::Breath => "breath",
        Effect::Spectrum => "spectrum",
        Effect::Rainbow => "rainbow",
    };
    format!(",{name},{}", channels(action.colour))
}

fn channels(colour: Rgb) -> String {
    format!("{},{},{}", colour.red, colour.green, colour.blue)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::thread;
    use std::time::Duration;

    use super::*;
    use crate::ProcessOutput;
    use crate::power_cfg::PowerCfg;

    /// A backend whose light tool only counts how often it was started.
    fn counting(runs: Arc<AtomicU32>) -> CliBackend {
        let run = move || -> Box<super::super::Run> {
            let runs = runs.clone();
            Box::new(move |_, _| {
                runs.fetch_add(1, Ordering::SeqCst);
                Ok(ProcessOutput {
                    exit_code: Some(0),
                    stdout: Vec::new(),
                    stderr: Vec::new(),
                })
            })
        };
        CliBackend::with_runners(
            "C:\\none\\fan.exe".into(),
            "C:\\none\\rgb.exe".into(),
            run(),
            run(),
            || true,
            PowerCfg::system(),
        )
    }

    #[test]
    fn a_write_stopped_while_it_waits_starts_no_tool() {
        let runs = Arc::new(AtomicU32::new(0));
        let backend = counting(runs.clone());
        let stop = AtomicBool::new(false);
        let command = LightCommand(Steps::Effects {
            speed: 0,
            length: 0,
            actions: Vec::new(),
            lights: vec![(0, 0)],
        });

        let sent = thread::scope(|scope| {
            // A status read holds the tool.
            let reading = backend.lighting.lock();
            let write = scope.spawn(|| backend.send(&command, &|| stop.load(Ordering::SeqCst)));
            thread::sleep(Duration::from_millis(100));
            stop.store(true, Ordering::SeqCst);
            drop(reading);
            write.join()
        });

        assert!(matches!(sent, Ok(Ok(false))), "{sent:?}");
        assert_eq!(runs.load(Ordering::SeqCst), 0);
    }
}
