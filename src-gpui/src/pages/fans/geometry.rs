//! Between curve values and positions in the plot, as fractions of its size.

use alien_core::{CurvePoint, MAX_BOOST, MAX_TEMPERATURE};

/// Fraction from the left and from the top.
pub fn position(point: CurvePoint) -> (f32, f32) {
    (
        f32::from(point.temperature) / f32::from(MAX_TEMPERATURE),
        1. - f32::from(point.boost) / f32::from(MAX_BOOST),
    )
}

/// The nearest curve value. Positions outside the plot are clamped.
pub fn value(across: f32, down: f32) -> CurvePoint {
    let whole = |fraction: f32| (fraction.clamp(0., 1.) * 100.).round() as u8;
    CurvePoint::new(whole(across), whole(1. - down))
}

/// Index of the handle within `radius` pixels of a pointer position.
pub fn hit(
    points: &[CurvePoint],
    pointer: (f32, f32),
    size: (f32, f32),
    radius: f32,
) -> Option<usize> {
    points
        .iter()
        .map(|&point| {
            let (across, down) = position(point);
            (across * size.0 - pointer.0).hypot(down * size.1 - pointer.1)
        })
        .enumerate()
        .filter(|(_, distance)| *distance <= radius)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(index, _)| index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_round_trip_and_clamp() {
        let point = CurvePoint::new(62, 45);
        let (across, down) = position(point);
        assert_eq!(value(across, down), point);
        assert_eq!(value(-1., -1.), CurvePoint::new(0, 100));
        assert_eq!(value(2., 2.), CurvePoint::new(100, 0));
    }

    #[test]
    fn the_nearest_handle_within_reach_is_hit() {
        let points = [CurvePoint::new(0, 0), CurvePoint::new(100, 100)];
        assert_eq!(hit(&points, (195., 6.), (200., 100.), 12.), Some(1));
        assert_eq!(hit(&points, (100., 50.), (200., 100.), 12.), None);
    }
}
