//! How stored values read on screen.

use alien_core::{CurveData, CurveError, Effect, LightSetting, PowerMode, Rgb, SavedCurve};

use crate::components::power_mode::PowerModeOption;

/// Modes offered for a profile: Manual and the codes the driver names.
pub const POWER_MODES: [u8; 7] = [0, 160, 161, 162, 163, 164, PowerMode::G_MODE_RAW];

pub fn power_mode(raw: u8) -> String {
    if raw == PowerMode::MANUAL_RAW {
        "Manual".to_string()
    } else {
        PowerModeOption::from_raw(raw).plain_name.to_string()
    }
}

pub fn curve(saved: &SavedCurve, fan_names: &[String]) -> String {
    let fan = fan_names
        .get(saved.fan)
        .cloned()
        .unwrap_or_else(|| format!("Fan {}", saved.fan + 1));
    match &saved.curve {
        CurveData::Usable(_) => format!("{fan}: custom curve, follows {}", saved.sensor_name),
        CurveData::Refused { reason, .. } => {
            let reason = match reason {
                CurveError::TooFewPoints => "it has fewer than 2 points",
                CurveError::OutOfRange(_) => "a temperature or boost is outside 0 to 100",
                CurveError::Unordered => "its temperatures go down",
                _ => "it does not start at 0 °C and end at 100 °C",
            };
            format!("{fan}: custom curve not used, {reason}. It will not be applied.")
        }
    }
}

pub fn light(setting: &LightSetting) -> String {
    let actions = setting.chain.actions();
    let first = actions.first().map_or_else(String::new, |action| {
        let Rgb { red, green, blue } = action.colour;
        let effect = match action.effect {
            Effect::Color => "Colour",
            Effect::Pulse => "Pulse",
            Effect::Morph => "Morph",
            Effect::Breath => "Breath",
            Effect::Spectrum => "Spectrum",
            Effect::Rainbow => "Rainbow",
        };
        format!("{effect} #{red:02X}{green:02X}{blue:02X}")
    });
    let more = match actions.len() {
        0 | 1 => String::new(),
        count => format!(", {count} actions"),
    };
    format!("Light {}: {first}{more}", setting.light.light)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_read_as_names() {
        assert_eq!(power_mode(0), "Manual");
        assert_eq!(power_mode(163), "Quiet");
        assert_eq!(power_mode(9), "Level 9");
    }
}
