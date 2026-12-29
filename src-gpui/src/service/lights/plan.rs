//! Which lights one colour goes to, and which are left out and why.

use alien_backend::{effect_refusal, is_light_controller};
use alien_core::{
    DetectedDevice, DetectedLight, Effect, EffectAction, EffectChain, EffectLength, EffectSpeed,
    LightAddress, LightingError, LightingInventory, Rgb,
};

const ABSENT: &str = "a registered light device is not connected";
const UNSURE_ONLY: &str = "the app is not sure what these lights are";
const UNSUPPORTED_ONLY: &str = "this device cannot show one steady colour";
const POWER_ONLY: &str = "only the power button light was found";
const NO_LIGHT: &str = "no light was found";

/// Why a light is not changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeftOutWhy {
    PowerButton,
    /// It has no name, or its device does not say which light is the power
    /// button.
    Unsure,
    Unsupported,
}

impl LeftOutWhy {
    pub const fn reason(self) -> &'static str {
        match self {
            Self::PowerButton => "The power button light is not changed.",
            Self::Unsure => "The app is not sure what this light is.",
            Self::Unsupported => "This device cannot show one steady colour.",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftOut {
    pub name: String,
    pub why: LeftOutWhy,
}

/// What a change of colour would do, known before it is asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LightPlan {
    pub(super) lights: Vec<LightAddress>,
    pub left_out: Vec<LeftOut>,
    refusal: Option<&'static str>,
    names_unchecked: bool,
}

impl LightPlan {
    /// A plan that changes nothing, for this reason.
    pub(super) fn refused(why: &'static str) -> Self {
        Self {
            refusal: Some(why),
            ..Self::default()
        }
    }

    /// How many lights would be changed.
    pub fn changes(&self) -> usize {
        self.lights.len()
    }

    /// Whether names come from a list for this model that may not match the
    /// computer. The question before the click should say so.
    pub fn names_unchecked(&self) -> bool {
        self.names_unchecked
    }

    /// Why nothing at all can be changed, if so.
    pub fn refusal(&self) -> Option<&'static str> {
        self.refusal
    }
}

pub(super) fn plan(inventory: &LightingInventory) -> LightPlan {
    let mut plan = LightPlan {
        names_unchecked: inventory.names_unchecked,
        ..LightPlan::default()
    };
    for device in &inventory.devices {
        let supported = takes_one_colour(device);
        let unguarded = may_hide_a_power_button(device);
        for light in &device.lights {
            match left_out(light, supported, unguarded) {
                Some(why) => plan.left_out.push(LeftOut {
                    name: name(light),
                    why,
                }),
                None => plan.lights.push(LightAddress {
                    device: device.id(),
                    light: light.id,
                }),
            }
        }
    }
    plan.refusal = if inventory.devices.iter().any(|d| !d.is_present()) {
        Some(ABSENT)
    } else {
        plan.lights.is_empty().then(|| nothing_left(&plan.left_out))
    };
    plan
}

/// Why there is no light to change.
fn nothing_left(left_out: &[LeftOut]) -> &'static str {
    let any = |why| left_out.iter().any(|light| light.why == why);
    if any(LeftOutWhy::Unsure) {
        UNSURE_ONLY
    } else if any(LeftOutWhy::Unsupported) {
        UNSUPPORTED_ONLY
    } else if any(LeftOutWhy::PowerButton) {
        POWER_ONLY
    } else {
        NO_LIGHT
    }
}

/// On API 4 a chassis controller has a power button among its lights. Without
/// knowing which it is, any of them could be. APIs 5, 7 and 8 are keyboards and
/// mice.
fn may_hide_a_power_button(device: &DetectedDevice) -> bool {
    device.api_version == Some(4)
        && !is_light_controller(device)
        && !device.lights.iter().any(|light| light.power_button)
}

fn left_out(light: &DetectedLight, supported: bool, unguarded: bool) -> Option<LeftOutWhy> {
    if light.power_button {
        Some(LeftOutWhy::PowerButton)
    } else if unguarded || light.name.trim().is_empty() {
        Some(LeftOutWhy::Unsure)
    } else {
        (!supported).then_some(LeftOutWhy::Unsupported)
    }
}

fn name(light: &DetectedLight) -> String {
    match light.name.trim() {
        "" => format!("Light {}", light.id),
        name => name.to_owned(),
    }
}

fn takes_one_colour(device: &DetectedDevice) -> bool {
    let black = Rgb {
        red: 0,
        green: 0,
        blue: 0,
    };
    steady(black).is_ok_and(|chain| effect_refusal(&chain, device.api_version).is_none())
}

/// One colour that stays, without an effect.
pub(super) fn steady(colour: Rgb) -> Result<EffectChain, LightingError> {
    EffectChain::new(vec![EffectAction {
        effect: Effect::Color,
        colour,
        speed: EffectSpeed(0),
        length: EffectLength(0),
    }])
}

/// The colour at `brightness` percent. No new command: the values are scaled.
pub(super) fn dimmed(colour: Rgb, brightness: u8) -> Rgb {
    let percent = u16::from(brightness.min(100));
    let scale = |channel: u8| {
        let scaled = (u16::from(channel) * percent + 50) / 100;
        u8::try_from(scaled).unwrap_or(u8::MAX)
    };
    Rgb {
        red: scale(colour.red),
        green: scale(colour.green),
        blue: scale(colour.blue),
    }
}
