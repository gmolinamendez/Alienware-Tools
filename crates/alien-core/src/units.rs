use crate::UnitError;

/// A share of a whole, from 0 to 100.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Percent(u8);

impl Percent {
    pub const MAX: u8 = 100;

    pub fn new(value: u8) -> Result<Self, UnitError> {
        if value <= Self::MAX {
            Ok(Self(value))
        } else {
            Err(UnitError::PercentOutOfRange(value))
        }
    }

    pub fn get(self) -> u8 {
        self.0
    }
}

/// A temperature in degrees Celsius.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Celsius(f32);

impl Celsius {
    pub const ABSOLUTE_ZERO: f32 = -273.15;

    pub fn new(degrees: f32) -> Result<Self, UnitError> {
        if degrees.is_finite() && degrees >= Self::ABSOLUTE_ZERO {
            Ok(Self(degrees))
        } else {
            Err(UnitError::InvalidTemperature(degrees))
        }
    }

    pub fn get(self) -> f32 {
        self.0
    }
}

/// A rotational speed in revolutions per minute.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rpm(u32);

impl Rpm {
    pub fn new(value: u32) -> Self {
        Self(value)
    }

    pub fn get(self) -> u32 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_accepts_bounds_and_rejects_above_100() {
        assert_eq!(Percent::new(0).map(Percent::get), Ok(0));
        assert_eq!(Percent::new(100).map(Percent::get), Ok(100));
        assert_eq!(Percent::new(101), Err(UnitError::PercentOutOfRange(101)));
    }

    #[test]
    fn celsius_rejects_impossible_values() {
        assert!(Celsius::new(Celsius::ABSOLUTE_ZERO).is_ok());
        assert!(Celsius::new(-274.0).is_err());
        assert!(Celsius::new(f32::NAN).is_err());
        assert!(Celsius::new(f32::INFINITY).is_err());
    }
}
