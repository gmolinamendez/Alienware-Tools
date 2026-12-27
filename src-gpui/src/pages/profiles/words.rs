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

/// F13 to F24, as Windows virtual-key codes.
pub const TRIGGER_KEYS: std::ops::RangeInclusive<u8> = 0x7c..=0x87;

pub fn trigger_key(code: u8) -> String {
    if TRIGGER_KEYS.contains(&code) {
        format!("F{}", u16::from(code) - 0x7c + 13)
    } else {
        format!("Key code {code}")
    }
}

pub fn curve(saved: &SavedCurve) -> String {
    let head = format!("Fan {} from {}", saved.fan + 1, saved.sensor_name);
    match &saved.curve {
        CurveData::Usable(curve) => format!("{head}: {} points", curve.points().len()),
        CurveData::Refused { reason, .. } => {
            let reason = match reason {
                CurveError::TooFewPoints => "it has fewer than 2 points",
                CurveError::OutOfRange(_) => "a temperature or boost is outside 0 to 100",
                CurveError::Unordered => "its temperatures go down",
                _ => "it does not start at 0 °C and end at 100 °C",
            };
            format!("{head}: not used, {reason}. It will not be applied.")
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
            _ => "Effect",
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
    fn modes_and_keys_read_as_names() {
        assert_eq!(power_mode(0), "Manual");
        assert_eq!(power_mode(163), "Quiet");
        assert_eq!(power_mode(9), "Level 9");
        assert_eq!(trigger_key(0x87), "F24");
        assert_eq!(trigger_key(65), "Key code 65");
    }
}
