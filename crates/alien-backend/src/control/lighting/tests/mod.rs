//! Every run of the tool is scripted. Nothing here starts a program.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use alien_core::{
    DeviceId, Effect, EffectAction, EffectChain, EffectLength, EffectSpeed, LightAddress,
    LightWrite, LightingInventory, PowerButtonConfirmation, Rgb,
};

mod refusals;
mod sending;

use super::*;
use crate::power_cfg::PowerCfg;
use crate::{CliBackend, ProcessError, ProcessOutput};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const PRODUCT: u16 = 1360;

fn status(dell: &str, api: &str) -> String {
    format!(
        "alienrgb-cli v10.2.1\nDell API {dell}, 1 low-level devices found.\n\
         USB Device selected\n\
         Device #0 - Lights, VID#6268, PID#{PRODUCT}, {api}, 2 lights\n  \
         Light ID#0 - Rear Ring\n  Light ID#2 - Power Button (Power button)\n\
         0 zones:\nDone.\n"
    )
}

const WROTE: &str = "alienrgb-cli v10.2.1\nDell API not found, 1 low-level devices found.\n\
                     USB Device selected\nDone.\n";

/// What the next runs of the tool answer, and what was asked of it.
#[derive(Default)]
struct Script {
    status: Mutex<String>,
    write: Mutex<Option<String>>,
    calls: Mutex<Vec<Vec<String>>>,
}

impl Script {
    fn set_status(&self, text: String) {
        if let Ok(mut status) = self.status.lock() {
            *status = text;
        }
    }

    /// `None` makes the write run out of time.
    fn set_write(&self, text: Option<&str>) {
        if let Ok(mut write) = self.write.lock() {
            *write = text.map(str::to_owned);
        }
    }

    fn calls(&self) -> Vec<Vec<String>> {
        self.calls.lock().map(|c| c.clone()).unwrap_or_default()
    }

    fn writes(&self) -> Vec<Vec<String>> {
        let mut calls = self.calls();
        calls.retain(|call| call.iter().any(|a| a.starts_with("set")));
        calls
    }
}

fn control(status_text: String) -> (LightingControl, Arc<Script>) {
    let script = Arc::new(Script::default());
    script.set_status(status_text);
    script.set_write(Some(WROTE));
    let tool = Arc::clone(&script);
    let run_rgb = Box::new(move |_: &std::path::Path, args: &[&str]| {
        if let Ok(mut calls) = tool.calls.lock() {
            calls.push(args.iter().map(ToString::to_string).collect());
        }
        let text = if args.contains(&"status") {
            tool.status.lock().ok().map(|status| status.clone())
        } else {
            tool.write.lock().ok().and_then(|write| write.clone())
        };
        text.map(|text| ProcessOutput {
            exit_code: Some(0),
            stdout: text.into_bytes(),
            stderr: Vec::new(),
        })
        .ok_or(ProcessError::Timeout(Duration::from_secs(1)))
    });
    let run_fan = Box::new(|_: &std::path::Path, _: &[&str]| Err(ProcessError::StillRunning));
    let no_powercfg = PowerCfg::new(None, Box::new(|_, _| Err(ProcessError::StillRunning)));
    let (fan, rgb) = ("fan".into(), "rgb".into());
    let backend = CliBackend::with_runners(fan, rgb, run_fan, run_rgb, || true, no_powercfg);
    (LightingControl::new(Arc::new(backend)), script)
}

fn light(id: u8) -> LightAddress {
    LightAddress {
        device: DeviceId {
            vendor_id: 6268,
            product_id: PRODUCT,
        },
        light: id,
    }
}

const RING: u8 = 0;
const BUTTON: u8 = 2;

fn action(effect: Effect, speed: u8, length: u8) -> EffectAction {
    EffectAction {
        effect,
        colour: Rgb {
            red: 1,
            green: 2,
            blue: 3,
        },
        speed: EffectSpeed(speed),
        length: EffectLength(length),
    }
}

fn chain(actions: &[EffectAction]) -> Result<EffectChain, alien_core::LightingError> {
    EffectChain::new(actions.to_vec())
}

fn ordinary(
    inventory: &LightingInventory,
    actions: &[EffectAction],
) -> Result<LightWrite, alien_core::LightingError> {
    LightWrite::automatic(inventory, &[light(RING)], chain(actions)?)
}

fn power(
    inventory: &LightingInventory,
    lights: &[u8],
    actions: &[EffectAction],
) -> Result<LightWrite, alien_core::LightingError> {
    let lights: Vec<_> = lights.iter().copied().map(light).collect();
    let confirmation = PowerButtonConfirmation::new(lights.clone(), chain(actions)?)?;
    LightWrite::confirmed(inventory, &lights, chain(actions)?, confirmation)
}

fn colours() -> [EffectAction; 2] {
    let mut battery = action(Effect::Color, 0, 0);
    battery.colour = Rgb {
        red: 4,
        green: 5,
        blue: 6,
    };
    [action(Effect::Color, 0, 0), battery]
}
