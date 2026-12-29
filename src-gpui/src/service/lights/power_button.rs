//! The colours the power button keeps: one confirmed write at a time, saved in
//! the laptop. No confirmation is held over: each write has its own.

use std::sync::Arc;

use alien_backend::{
    BackendError, LightWriteError, LightingControl, is_light_controller, power_button_refusal,
};
use alien_core::{
    EffectChain, LightAddress, LightWrite, LightingError, LightingInventory,
    PowerButtonConfirmation, Rgb,
};
use gpui_kit::{AppContext as _, Context};

use super::super::Service;
use super::super::control::other_apps::light_refusal;
use super::super::processes::Processes;
use super::{CHANGED, OTHER_COPY, plan};

/// Light 4 of the known controller.
const POWER_LIGHT: u8 = 4;
const NOT_MONITORING: &str = "turn monitoring on first";
const BUSY: &str = "another light change is still running";
const ABSENT: &str = "a light this laptop knows is not connected";
const NO_LIGHT: &str = "no supported light was found";
const STOPPED: &str = "the light change was stopped";

/// The button a write would go to, as the user saw it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PowerPlan {
    light: LightAddress,
    pub api_version: Option<u8>,
    refusal: Option<&'static str>,
}

impl PowerPlan {
    /// Why nothing can be saved now, if so.
    pub fn refusal(&self) -> Option<&'static str> {
        self.refusal
    }
}

/// How the latest save ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PowerResult {
    /// The tool finished. Whether the button changed cannot be read.
    Sent,
    /// Nothing reached the button, for this reason.
    NotSent(String),
    /// The button may have changed. The text is the tool's error.
    Failed(String),
}

impl PowerResult {
    /// The words for the user.
    pub fn message(&self) -> String {
        match self {
            Self::Sent => "Sent. Look at the button to check.".to_owned(),
            Self::NotSent(why) => format!("Nothing was sent: {why}."),
            Self::Failed(_) => "This failed. The button colour may have changed.".to_owned(),
        }
    }
}

#[derive(Default)]
pub(super) struct PowerButton {
    /// Set while a save runs, to stop it before the tool starts.
    pub(super) saving: Option<Arc<LightingControl>>,
    result: Option<PowerResult>,
}

/// `None` if this laptop has no power button the app can name and write.
fn power_plan(inventory: &LightingInventory) -> Option<PowerPlan> {
    let device = inventory.devices.iter().find(|device| {
        is_light_controller(device) && power_button_refusal(device.api_version).is_none()
    })?;
    device
        .lights
        .iter()
        .find(|light| light.id == POWER_LIGHT && light.power_button)?;
    let absent = inventory.devices.iter().any(|device| !device.is_present());
    Some(PowerPlan {
        light: LightAddress {
            device: device.id(),
            light: POWER_LIGHT,
        },
        api_version: device.api_version,
        refusal: absent.then_some(ABSENT),
    })
}

/// The two colours in the order the tool takes them: plugged in, then battery.
pub fn power_chain(plugged_in: Rgb, on_battery: Rgb) -> Result<EffectChain, LightingError> {
    let mut actions = plan::steady(plugged_in)?.actions().to_vec();
    actions.extend_from_slice(plan::steady(on_battery)?.actions());
    EffectChain::new(actions)
}

impl Service {
    /// `None` until the lights were read, or if there is no button to write.
    pub fn power_plan(&self) -> Option<PowerPlan> {
        self.lights.writer.as_ref()?;
        let mut plan = power_plan(self.lighting.inventory()?)?;
        if !self.config().config().settings.monitoring.enabled {
            plan.refusal = Some(NOT_MONITORING);
        }
        Some(plan)
    }

    pub fn power_saving(&self) -> bool {
        self.lights.power.saving.is_some()
    }

    pub fn power_result(&self) -> Option<&PowerResult> {
        self.lights.power.result.as_ref()
    }

    pub(in crate::service) fn set_power_button(
        &mut self,
        plugged_in: Rgb,
        on_battery: Rgb,
        shown: PowerPlan,
        cx: &mut Context<Self>,
    ) {
        let Some(writer) = self.lights.writer.clone() else {
            return;
        };
        if let Some(why) = self.power_held_back() {
            // A save that runs keeps the line for its own result.
            if !self.power_saving() {
                self.lights.power.result = Some(PowerResult::NotSent(why.to_owned()));
                cx.notify();
            }
            return;
        }
        let control = Arc::new(LightingControl::new(writer));
        self.lights.writing = true;
        self.lights.power.saving = Some(control.clone());
        self.lights.power.result = None;
        cx.notify();
        let processes = self.lights.processes.clone();
        let colours = (plugged_in, on_battery);
        let saving =
            cx.background_spawn(async move { save(&control, &processes, colours, &shown) });
        cx.spawn(async move |service, cx| {
            let (result, changed) = saving.await;
            // Fails only if the service is gone.
            let _ = service.update(cx, |service, cx| {
                service.lights.writing = false;
                service.lights.power.saving = None;
                // Also after control went off: a started write cannot be recalled.
                service.lights.power.result = Some(result);
                if let Some(inventory) = changed {
                    service.lighting.replace(inventory);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn power_held_back(&self) -> Option<&'static str> {
        if !self.is_single_copy() {
            Some(OTHER_COPY)
        } else if !self.config().config().settings.monitoring.enabled {
            Some(NOT_MONITORING)
        } else {
            // Writing, or the lights are being read for Change lights.
            let enabling = self.light_phase() == super::LightPhase::Enabling;
            (self.lights.writing || enabling).then_some(BUSY)
        }
    }
}

/// Reads, checks that the button is still the one the user saw, and writes it.
/// The lights are returned if they are not.
fn save(
    control: &LightingControl,
    processes: &Processes,
    (plugged_in, on_battery): (Rgb, Rgb),
    shown: &PowerPlan,
) -> (PowerResult, Option<LightingInventory>) {
    if let Some(why) = light_refusal(&processes()) {
        return (PowerResult::NotSent(why.to_owned()), None);
    }
    let (permit, chosen) = match control.enable() {
        Ok(enabled) => enabled,
        Err(error) => return (result_of(error), None),
    };
    if power_plan(&chosen).as_ref() != Some(shown) {
        return (PowerResult::NotSent(CHANGED.to_owned()), Some(chosen));
    }
    let write = power_chain(plugged_in, on_battery).and_then(|chain| {
        let lights = vec![shown.light];
        let confirmation = PowerButtonConfirmation::new(lights.clone(), chain.clone())?;
        LightWrite::confirmed(&chosen, &lights, chain, confirmation)
    });
    let sent = write
        .map_err(LightWriteError::Guard)
        .and_then(|write| control.apply_power_button(&permit, &chosen, write));
    let result = match sent {
        Ok(_) => PowerResult::Sent,
        Err(error) => result_of(error),
    };
    (result, None)
}

/// The backend's reasons speak of devices and lights; the user has a laptop and
/// a button.
fn result_of(error: LightWriteError) -> PowerResult {
    let not_sent = |why: &str| PowerResult::NotSent(why.to_owned());
    match error {
        LightWriteError::Off => not_sent(STOPPED),
        LightWriteError::Refused(_) | LightWriteError::Guard(_) => not_sent(CHANGED),
        LightWriteError::NotSent(BackendError::NoLightDevice) => not_sent(NO_LIGHT),
        LightWriteError::NotSent(error) => PowerResult::NotSent(error.to_string()),
        LightWriteError::Failed(error) => PowerResult::Failed(error.to_string()),
    }
}
