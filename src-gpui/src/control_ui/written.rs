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
        WriteOutcome::Failed(error) => failed(write.setting, error),
        WriteOutcome::CurvesRefused(refusal) => refusal.to_string(),
        WriteOutcome::NotStarted(reason) => {
            let reason = reason.trim_end_matches('.');
            match write.setting {
                Setting::Curves => format!("The curves were not started: {reason}."),
                _ => format!("{name} was not applied: {reason}."),
            }
        }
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
fn failed(setting: Setting, error: &BackendError) -> String {
    // A boost write is two writes: the first may be stored when the second fails.
    let maybe_sent = setting == Setting::CpuBoost;
    match error {
        BackendError::ControlOff => "Cooling control is off.".into(),
        BackendError::NotRecorded => {
            "The old CPU boost mode could not be saved, so nothing was changed.".into()
        }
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
        BackendError::Unavailable | BackendError::Busy if !maybe_sent => {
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
    fn a_write_not_started_is_worded_for_what_was_asked() {
        let refused = || WriteOutcome::NotStarted("Close it first.".to_owned());

        assert_eq!(
            said(Setting::Curves, refused()),
            "The curves were not started: Close it first."
        );
        assert_eq!(
            said(Setting::Xmp, refused()),
            "XMP memory profile was not applied: Close it first."
        );
        let busy = WriteOutcome::Failed(Arc::new(BackendError::Busy));
        assert!(!said(Setting::CpuBoost, busy).contains("Nothing was changed."));
    }

    #[test]
    fn only_a_refusal_before_the_write_says_nothing_changed() {
        let failed = |error| said(Setting::PowerMode, WriteOutcome::Failed(Arc::new(error)));

        assert!(failed(BackendError::Busy).contains("Nothing was changed."));
        assert!(!failed(BackendError::Rejected).contains("Nothing was changed."));
    }
}
