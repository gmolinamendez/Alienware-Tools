//! What became of a write, in words. Design 6.3.

use alien_backend::BackendError;

use crate::components::power_mode::PowerModeOption;
use crate::service::{LastWrite, Setting, WriteOutcome};

pub(crate) fn written(write: &LastWrite) -> String {
    let setting = match write.setting {
        Setting::PowerMode => "Power mode",
        Setting::Curves => "Fan curve",
        Setting::CpuBoost => "CPU boost mode",
        Setting::Tcc => "Temperature limit",
        Setting::Xmp => "XMP memory profile",
    };
    written_as(write, setting)
}

/// The same, calling what was written what the user knows it as.
pub(crate) fn written_as(write: &LastWrite, name: &str) -> String {
    match &write.outcome {
        WriteOutcome::Confirmed => format!("{name} applied."),
        WriteOutcome::Differs(value) => format!(
            "{name} was not applied. The computer reports {}.",
            reported(write.setting, *value)
        ),
        WriteOutcome::Unconfirmed => {
            format!("{name} could not be confirmed. Check the current value before trying again.")
        }
        WriteOutcome::Failed(error) => failed(error),
        WriteOutcome::CurvesRefused(refusal) => refusal.to_string(),
        WriteOutcome::NotStarted(reason) => format!("The curves were not started: {reason}."),
    }
}

fn reported(setting: Setting, value: u8) -> String {
    match setting {
        Setting::PowerMode => PowerModeOption::from_raw(value).plain_name.to_string(),
        Setting::Tcc => format!("{value} °C"),
        Setting::Xmp if value == 0 => "Off".into(),
        Setting::Xmp => format!("profile {value}"),
        Setting::Curves | Setting::CpuBoost => value.to_string(),
    }
}

/// A failure after a write was sent never says that nothing was changed.
fn failed(error: &BackendError) -> String {
    match error {
        BackendError::ControlOff => "Cooling control is off.".into(),
        BackendError::GModeOn => "Turn G-Mode off first.".into(),
        BackendError::GModeNeedsKeyboard => {
            "Turn G-Mode off with the G-Mode key on the keyboard.".into()
        }
        BackendError::NoReturnMode => "Choose a normal power mode first.".into(),
        BackendError::Unsupported(feature) => format!("This computer has no {feature}."),
        BackendError::InvalidValue(_) => "That value cannot be used.".into(),
        BackendError::Unreadable(what) => {
            format!("{what} could not be read, so nothing was changed.")
        }
        BackendError::NoFanDevice => "No supported fan hardware.".into(),
        BackendError::NotAdministrator => "Fan control needs administrator rights.".into(),
        BackendError::Unavailable | BackendError::Busy => {
            "The hardware service did not respond. Nothing was changed.".into()
        }
        BackendError::TccOutOfRange { min, max } => {
            format!("The temperature limit must be between {min} and {max} °C.")
        }
        _ => "The change may not have been applied. Check the current value.".into(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn said(setting: Setting, outcome: WriteOutcome) -> String {
        written(&LastWrite { setting, outcome })
    }

    #[test]
    fn a_value_that_did_not_take_is_named() {
        assert_eq!(
            said(Setting::Tcc, WriteOutcome::Differs(100)),
            "Temperature limit was not applied. The computer reports 100 °C."
        );
    }

    #[test]
    fn only_a_refusal_before_the_write_says_nothing_changed() {
        let failed = |error| said(Setting::PowerMode, WriteOutcome::Failed(Arc::new(error)));

        assert!(failed(BackendError::Busy).contains("Nothing was changed."));
        assert!(!failed(BackendError::Rejected).contains("Nothing was changed."));
    }
}
