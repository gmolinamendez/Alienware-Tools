//! Lighting writes through `alienrgb-cli`, one process per command.

use std::sync::{MutexGuard, PoisonError};

use alien_core::{Effect, EffectAction, Rgb};

use super::{CliBackend, LIGHTING_ARGS, read, rgb_output};
use crate::BackendError;
use crate::control::{LightCommand, LightingState, LightingWriter, Steps};

impl LightingWriter for CliBackend {
    fn state_for_write(&self) -> Result<LightingState, BackendError> {
        let _running = self.wait_for_lighting()?;
        let text = read(&*self.run_rgb, &self.rgb_cli, &LIGHTING_ARGS)?;
        Ok(LightingState {
            inventory: rgb_output::parse_status(&text)?,
            dell_software_loaded: text.lines().any(|line| line.starts_with("Dell API ready")),
        })
    }

    fn send(&self, command: &LightCommand) -> Result<(), BackendError> {
        let _running = self.wait_for_lighting()?;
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
        Ok(())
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
