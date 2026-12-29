//! The fan settings a profile, or the file as a whole, can hold. TCC and XMP
//! have no place here: each needs its own confirmation.

use super::ProfileError;
use crate::{CurveError, CurvePoint, FanCurve, TemperatureReading};

/// A curve as it was saved. A refused one is kept as it was, to be shown
/// read-only until the user replaces it. It is never repaired or applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CurveData {
    Usable(FanCurve),
    /// Show the design's text for the reason, and these points. The error's
    /// own message can name a clamped point, such as 0 for a saved -5.
    Refused {
        /// Temperature and boost.
        points: Vec<(i64, i64)>,
        reason: CurveError,
    },
}

impl CurveData {
    pub fn check(points: Vec<(i64, i64)>) -> Self {
        match curve(&points) {
            Ok(curve) => Self::Usable(curve),
            Err(reason) => Self::Refused { points, reason },
        }
    }

    pub fn points(&self) -> Vec<(i64, i64)> {
        match self {
            Self::Usable(curve) => curve
                .points()
                .iter()
                .map(|point| (point.temperature.into(), point.boost.into()))
                .collect(),
            Self::Refused { points, .. } => points.clone(),
        }
    }
}

fn curve(points: &[(i64, i64)]) -> Result<FanCurve, CurveError> {
    let byte = |value: i64| u8::try_from(value.clamp(0, u8::MAX.into())).unwrap_or(u8::MAX);
    let mut narrowed = Vec::with_capacity(points.len());
    for &(temperature, boost) in points {
        let point = CurvePoint::new(byte(temperature), byte(boost));
        if (i64::from(point.temperature), i64::from(point.boost)) != (temperature, boost) {
            // Only the error names the clamped point. The curve is not used.
            return Err(CurveError::OutOfRange(point));
        }
        narrowed.push(point);
    }
    FanCurve::from_points(&narrowed)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedCurve {
    pub fan: usize,
    /// The sensor's position in a reading.
    pub sensor: usize,
    /// What the sensor was called, so that a curve whose sensor has moved can
    /// be noticed.
    pub sensor_name: String,
    pub curve: CurveData,
}

impl SavedCurve {
    /// Where the sensor of this name is now: at its old position, or else the
    /// only one of that name.
    pub fn position_in(&self, sensors: &[TemperatureReading]) -> Option<usize> {
        let named = |sensor: &TemperatureReading| sensor.name == self.sensor_name;
        if sensors.get(self.sensor).is_some_and(named) {
            return Some(self.sensor);
        }
        let mut found = sensors
            .iter()
            .enumerate()
            .filter(|(_, sensor)| named(sensor));
        let (position, _) = found.next()?;
        found.next().is_none().then_some(position)
    }
}

/// Raw mode codes, as the machine reports them. What manual mode and G-mode
/// may do is for the backend to decide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerModes {
    pub ac: u8,
    /// `None` uses the AC mode.
    pub battery: Option<u8>,
}

/// The one cooling choice the user made. It is stored, never worked out from
/// the modes and curves beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoolingChoice {
    /// The quiet power mode. No curves run.
    Quiet,
    /// The balanced power mode. No curves run.
    Balanced,
    /// Every fan at full. The curves are built when applied, none are stored.
    Maximum,
    /// The settings' own curves, else the shared ones.
    Custom,
    /// G-mode on and CPU boost Aggressive while plugged in.
    FullGaming,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FanSettings {
    /// `None` is not chosen yet, and never starts curves.
    cooling: Option<CoolingChoice>,
    power_modes: Option<PowerModes>,
    curves: Vec<SavedCurve>,
}

impl FanSettings {
    /// `None` for `power_modes` leaves the mode as it is. Refuses two curves
    /// for one fan and sensor.
    pub fn new(
        power_modes: Option<PowerModes>,
        curves: Vec<SavedCurve>,
    ) -> Result<Self, ProfileError> {
        for (position, saved) in curves.iter().enumerate() {
            let same = |other: &SavedCurve| (other.fan, other.sensor) == (saved.fan, saved.sensor);
            if curves.iter().skip(position + 1).any(same) {
                return Err(ProfileError::RepeatedCurve {
                    fan: saved.fan,
                    sensor: saved.sensor,
                });
            }
        }
        Ok(Self {
            cooling: None,
            power_modes,
            curves,
        })
    }

    #[must_use]
    pub fn with_cooling(mut self, cooling: Option<CoolingChoice>) -> Self {
        self.cooling = cooling;
        self
    }

    pub fn cooling(&self) -> Option<CoolingChoice> {
        self.cooling
    }

    pub fn power_modes(&self) -> Option<PowerModes> {
        self.power_modes
    }

    pub fn curves(&self) -> &[SavedCurve] {
        &self.curves
    }
}
