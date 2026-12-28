//! Fan curves: boost percent over temperature, as `alienfan-mon` reads them.
//! Nothing here draws, saves or writes to hardware.

mod editor;

pub use editor::CurveEditor;

/// The highest temperature in degrees Celsius a point can have.
pub const MAX_TEMPERATURE: u8 = 100;
/// The highest boost percent a point can have.
pub const MAX_BOOST: u8 = 100;

/// Temperature in degrees Celsius and boost in percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurvePoint {
    pub temperature: u8,
    pub boost: u8,
}

impl CurvePoint {
    pub const fn new(temperature: u8, boost: u8) -> Self {
        Self { temperature, boost }
    }

    fn check_range(self) -> Result<Self, CurveError> {
        if self.temperature <= MAX_TEMPERATURE && self.boost <= MAX_BOOST {
            Ok(self)
        } else {
            Err(CurveError::OutOfRange(self))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CurveError {
    #[error("a curve needs at least 2 points")]
    TooFewPoints,
    #[error("temperature and boost must be 0 to 100, got {} and {}", .0.temperature, .0.boost)]
    OutOfRange(CurvePoint),
    #[error("temperatures must not decrease")]
    Unordered,
    #[error("the first point must be at 0 and the last at 100 degrees")]
    MissingEndpoint,
    #[error("there is no point {0}")]
    NoSuchPoint(usize),
    #[error("the first and last points cannot be removed")]
    EndpointFixed,
}

/// At least two points, from 0 to 100 degrees, in temperature order. Curves
/// made elsewhere may repeat a temperature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FanCurve {
    points: Vec<CurvePoint>,
}

impl Default for FanCurve {
    fn default() -> Self {
        Self {
            points: vec![
                CurvePoint::new(0, 0),
                CurvePoint::new(MAX_TEMPERATURE, MAX_BOOST),
            ],
        }
    }
}

impl FanCurve {
    /// Takes an existing curve as it is. The points are borrowed, so a caller
    /// can still show the ones that are refused.
    pub fn from_points(points: &[CurvePoint]) -> Result<Self, CurveError> {
        let (Some(first), Some(last), true) = (points.first(), points.last(), points.len() >= 2)
        else {
            return Err(CurveError::TooFewPoints);
        };
        if first.temperature != 0 || last.temperature != MAX_TEMPERATURE {
            return Err(CurveError::MissingEndpoint);
        }
        for point in points {
            point.check_range()?;
        }
        if !points.is_sorted_by_key(|point| point.temperature) {
            return Err(CurveError::Unordered);
        }
        Ok(Self {
            points: points.to_vec(),
        })
    }

    pub fn points(&self) -> &[CurvePoint] {
        &self.points
    }

    /// Linear between points with integer division, rounding the slope term
    /// toward zero as the C++ monitor does. Above the last point, its boost.
    pub fn boost_at(&self, temperature: u8) -> u8 {
        let segment = self
            .points
            .iter()
            .zip(self.points.iter().skip(1))
            .find(|(_, high)| temperature <= high.temperature);
        let Some((low, high)) = segment else {
            return self.points.last().map_or(0, |last| last.boost);
        };
        let width = i32::from(high.temperature) - i32::from(low.temperature);
        let rise = i32::from(high.boost) - i32::from(low.boost);
        let into = i32::from(temperature) - i32::from(low.temperature);
        let slope_term = (rise * into).checked_div(width).unwrap_or(0);
        u8::try_from(i32::from(low.boost) + slope_term).unwrap_or(low.boost)
    }

    /// Whether any point has less boost than the one before it.
    pub fn boost_drops(&self) -> bool {
        self.points
            .iter()
            .zip(self.points.iter().skip(1))
            .any(|(low, high)| high.boost < low.boost)
    }
}

/// The boost for one fan driven by several sensors: the highest wins. Takes
/// each active sensor's curve with its current temperature. `None` if there
/// are none.
///
/// Do not simply leave out a sensor that could not be read: that could lower
/// the fans. What to do then is for the control loop to decide.
pub fn highest_boost<'a>(sensors: impl IntoIterator<Item = (&'a FanCurve, u8)>) -> Option<u8> {
    sensors
        .into_iter()
        .map(|(curve, temperature)| curve.boost_at(temperature))
        .max()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn curve(points: &[(u8, u8)]) -> Result<FanCurve, CurveError> {
        let points: Vec<_> = points.iter().map(|&(t, b)| CurvePoint::new(t, b)).collect();
        FanCurve::from_points(&points)
    }

    #[test]
    fn a_new_curve_runs_from_zero_to_full() {
        let new = FanCurve::default();

        assert_eq!(
            new.points(),
            [CurvePoint::new(0, 0), CurvePoint::new(100, 100)]
        );
        assert_eq!((new.boost_at(0), new.boost_at(55)), (0, 55));
        assert!(!new.boost_drops());
    }

    #[test]
    fn divides_like_the_monitor_in_both_directions() -> Result<(), CurveError> {
        let rising = curve(&[(0, 0), (3, 10), (100, 100)])?;
        let falling = curve(&[(0, 10), (3, 0), (100, 0)])?;

        // 10 / 3 and -10 / 3 both lose their fraction toward zero.
        assert_eq!((rising.boost_at(1), falling.boost_at(1)), (3, 7));
        assert_eq!((rising.boost_at(3), rising.boost_at(150)), (10, 100));
        assert!(falling.boost_drops());
        Ok(())
    }

    #[test]
    fn a_repeated_temperature_takes_the_point_before_it() -> Result<(), CurveError> {
        let step = curve(&[(0, 0), (50, 20), (50, 80), (100, 80)])?;
        let at_zero = curve(&[(0, 30), (0, 60), (100, 60)])?;

        assert_eq!((step.boost_at(50), step.boost_at(51)), (20, 80));
        assert_eq!((at_zero.boost_at(0), at_zero.boost_at(1)), (30, 60));
        Ok(())
    }

    #[test]
    fn refuses_shapes_that_are_not_a_curve() {
        let cases: [(&[(u8, u8)], CurveError); 5] = [
            (&[(0, 0)], CurveError::TooFewPoints),
            (&[(1, 0), (100, 100)], CurveError::MissingEndpoint),
            (&[(0, 0), (99, 100)], CurveError::MissingEndpoint),
            (
                &[(0, 101), (100, 100)],
                CurveError::OutOfRange(CurvePoint::new(0, 101)),
            ),
            (&[(0, 0), (60, 1), (40, 2), (100, 3)], CurveError::Unordered),
        ];

        for (points, expected) in cases {
            assert_eq!(curve(points), Err(expected));
        }
    }

    #[test]
    fn the_highest_sensor_wins() -> Result<(), CurveError> {
        let cool = curve(&[(0, 0), (100, 50)])?;
        let hot = FanCurve::default();

        assert_eq!(highest_boost([(&cool, 90), (&hot, 40)]), Some(45));
        assert_eq!(highest_boost([(&cool, 90), (&hot, 60)]), Some(60));
        assert_eq!(highest_boost([]), None);
        Ok(())
    }
}
