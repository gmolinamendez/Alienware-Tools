//! How the latest write went.

use std::fmt;
use std::sync::Arc;

use alien_backend::BackendError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    PowerMode,
    Curves,
    CpuBoost,
    Tcc,
    Xmp,
}

#[derive(Debug, Clone)]
pub struct LastWrite {
    pub setting: Setting,
    pub outcome: WriteOutcome,
}

#[derive(Debug, Clone)]
pub enum WriteOutcome {
    /// Read back from the computer.
    Confirmed,
    /// The computer reports this instead: a power mode code, a temperature
    /// limit or an XMP profile.
    Differs(u8),
    /// Sent, but the value could not be read back.
    Unconfirmed,
    /// The backend's error. Its kind says whether anything may have been sent.
    Failed(Arc<BackendError>),
    /// Nothing was sent.
    CurvesRefused(CurveRefusal),
    /// The curves were not started, for this reason.
    NotStarted(String),
}

/// Why curves cannot be started. Each names what is at fault.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CurveRefusal {
    /// No reading yet, so the fans and sensors are not known.
    NoReading,
    /// Every fan needs a curve, also one that reads 0 RPM.
    FansWithoutCurve(Vec<String>),
    /// A saved curve that cannot be used, by fan.
    UnusableCurve(Vec<String>),
    /// A sensor of a curve is gone or has another name now, by saved name.
    SensorChanged(Vec<String>),
}

impl fmt::Display for CurveRefusal {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoReading => write!(to, "The fans and sensors have not been read yet."),
            Self::FansWithoutCurve(fans) => {
                let verb = if fans.len() == 1 { "needs" } else { "need" };
                write!(to, "{} {verb} a curve first.", listed(fans))
            }
            Self::UnusableCurve(fans) => {
                write!(to, "The saved curve of {} cannot be used.", listed(fans))
            }
            Self::SensorChanged(sensors) => {
                write!(to, "The sensors have changed: {}.", listed(sensors))
            }
        }
    }
}

/// "a", "a and b" or "a, b and c".
fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [only] => only.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_names_the_fans() {
        let fans = ["CPU fan 2", "GPU fan 4"].map(str::to_owned).to_vec();

        let message = CurveRefusal::FansWithoutCurve(fans).to_string();

        assert_eq!(message, "CPU fan 2 and GPU fan 4 need a curve first.");
    }
}
