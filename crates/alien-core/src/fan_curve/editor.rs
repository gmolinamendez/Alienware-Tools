//! Editing a curve, with undo.

use std::mem;

use super::{CurveError, CurvePoint, FanCurve, MAX_BOOST};

/// A curve being edited. Each call that changes it is one undo step, so call
/// once when a drag ends rather than on every movement.
#[derive(Debug, Clone, Default)]
pub struct CurveEditor {
    curve: FanCurve,
    undo: Vec<FanCurve>,
    redo: Vec<FanCurve>,
}

impl CurveEditor {
    pub fn new(curve: FanCurve) -> Self {
        Self {
            curve,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    pub fn curve(&self) -> &FanCurve {
        &self.curve
    }

    /// Adds a point, or sets the boost of the one already at its temperature.
    /// Returns its index.
    pub fn add(&mut self, point: CurvePoint) -> Result<usize, CurveError> {
        let point = point.check_range()?;
        let mut points = self.curve.points.clone();
        let index = points.partition_point(|other| other.temperature < point.temperature);
        match points.get_mut(index) {
            Some(existing) if existing.temperature == point.temperature => {
                existing.boost = point.boost;
            }
            _ => points.insert(index, point),
        }
        self.commit(points);
        Ok(index)
    }

    /// Moves a point as far toward `target` as the rules allow and returns
    /// where it ended. The first and last points only move vertically. Others
    /// stop 1 degree short of their neighbours. No other point changes.
    pub fn move_point(
        &mut self,
        index: usize,
        target: CurvePoint,
    ) -> Result<CurvePoint, CurveError> {
        let mut points = self.curve.points.clone();
        let current = *points.get(index).ok_or(CurveError::NoSuchPoint(index))?;
        let previous = index.checked_sub(1).and_then(|before| points.get(before));
        let temperature = match (previous, points.get(index + 1)) {
            (Some(previous), Some(next)) => {
                reachable_temperature(current, target.temperature, *previous, *next)
            }
            _ => current.temperature,
        };
        let moved = CurvePoint::new(temperature, target.boost.min(MAX_BOOST));
        if let Some(point) = points.get_mut(index) {
            *point = moved;
        }
        self.commit(points);
        Ok(moved)
    }

    pub fn remove(&mut self, index: usize) -> Result<(), CurveError> {
        let count = self.curve.points.len();
        if index >= count {
            return Err(CurveError::NoSuchPoint(index));
        }
        if index == 0 || index == count - 1 {
            return Err(CurveError::EndpointFixed);
        }
        let mut points = self.curve.points.clone();
        points.remove(index);
        self.commit(points);
        Ok(())
    }

    /// The temperature halfway from a point to the next one, rounded down.
    /// From the last point, the previous gap is used. `None` if there is no
    /// room.
    pub fn insertion_temperature(&self, index: usize) -> Option<u8> {
        let points = &self.curve.points;
        points.get(index)?;
        let start = index.min(points.len().checked_sub(2)?);
        let low = points.get(start)?.temperature;
        let high = points.get(start + 1)?.temperature;
        (high - low > 1).then(|| low + (high - low) / 2)
    }

    /// Returns whether there was anything to undo.
    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.undo.pop() else {
            return false;
        };
        self.redo.push(mem::replace(&mut self.curve, previous));
        true
    }

    /// Returns whether there was anything to redo.
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.undo.push(mem::replace(&mut self.curve, next));
        true
    }

    fn commit(&mut self, points: Vec<CurvePoint>) {
        if points == self.curve.points {
            return;
        }
        let previous = mem::replace(&mut self.curve, FanCurve { points });
        self.undo.push(previous);
        self.redo.clear();
    }
}

/// A point that shares a temperature can only move away from it, and only to
/// the side that has room.
fn reachable_temperature(
    current: CurvePoint,
    wanted: u8,
    previous: CurvePoint,
    next: CurvePoint,
) -> u8 {
    let now = current.temperature;
    if wanted > now {
        wanted.min(next.temperature.saturating_sub(1)).max(now)
    } else if wanted < now {
        wanted.max(previous.temperature + 1).min(now)
    } else {
        now
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor(points: &[(u8, u8)]) -> Result<CurveEditor, CurveError> {
        let points = points.iter().map(|&(t, b)| CurvePoint::new(t, b));
        FanCurve::from_points(points.collect()).map(CurveEditor::new)
    }

    fn shape(editor: &CurveEditor) -> Vec<(u8, u8)> {
        let points = editor.curve().points().iter();
        points.map(|p| (p.temperature, p.boost)).collect()
    }

    #[test]
    fn adds_in_order_and_sets_the_boost_of_a_taken_temperature() -> Result<(), CurveError> {
        let mut editor = CurveEditor::default();

        assert_eq!(editor.add(CurvePoint::new(60, 30)), Ok(1));
        assert_eq!(editor.add(CurvePoint::new(60, 40)), Ok(1));
        assert_eq!(editor.add(CurvePoint::new(100, 90)), Ok(2));

        assert_eq!(shape(&editor), [(0, 0), (60, 40), (100, 90)]);
        assert!(editor.add(CurvePoint::new(101, 0)).is_err());
        Ok(())
    }

    #[test]
    fn endpoints_move_vertically_and_others_stop_short_of_neighbours() -> Result<(), CurveError> {
        let mut editor = editor(&[(0, 0), (40, 20), (60, 50), (100, 100)])?;

        editor.move_point(0, CurvePoint::new(30, 10))?;
        editor.move_point(3, CurvePoint::new(70, 90))?;
        let right = editor.move_point(1, CurvePoint::new(90, 200))?;
        let left = editor.move_point(2, CurvePoint::new(0, 5))?;

        assert_eq!(
            (right, left),
            (CurvePoint::new(59, 100), CurvePoint::new(60, 5))
        );
        assert_eq!(shape(&editor), [(0, 10), (59, 100), (60, 5), (100, 90)]);
        Ok(())
    }

    #[test]
    fn a_shared_temperature_stays_until_the_point_leaves_it() -> Result<(), CurveError> {
        let imported = [(0, 0), (50, 20), (50, 80), (100, 100)];
        let mut editor = editor(&imported)?;

        // Blocked on the side of the twin, free to change boost.
        editor.move_point(1, CurvePoint::new(70, 20))?;
        editor.move_point(2, CurvePoint::new(30, 80))?;
        assert_eq!(shape(&editor), imported);
        editor.move_point(1, CurvePoint::new(50, 25))?;
        editor.move_point(2, CurvePoint::new(55, 80))?;

        assert_eq!(shape(&editor), [(0, 0), (50, 25), (55, 80), (100, 100)]);
        Ok(())
    }

    #[test]
    fn removes_inner_points_only() -> Result<(), CurveError> {
        let mut editor = editor(&[(0, 0), (50, 50), (100, 100)])?;

        assert_eq!(editor.remove(0), Err(CurveError::EndpointFixed));
        assert_eq!(editor.remove(2), Err(CurveError::EndpointFixed));
        assert_eq!(editor.remove(3), Err(CurveError::NoSuchPoint(3)));
        editor.remove(1)?;

        assert_eq!(shape(&editor), [(0, 0), (100, 100)]);
        Ok(())
    }

    #[test]
    fn finds_room_for_an_inserted_point() -> Result<(), CurveError> {
        let editor = editor(&[(0, 0), (1, 0), (90, 50), (100, 100)])?;

        let found: Vec<Option<u8>> = (0..5).map(|i| editor.insertion_temperature(i)).collect();

        assert_eq!(found, [None, Some(45), Some(95), Some(95), None]);
        Ok(())
    }

    #[test]
    fn undo_and_redo_walk_the_changes_and_a_new_edit_drops_redo() -> Result<(), CurveError> {
        let mut editor = CurveEditor::default();
        editor.add(CurvePoint::new(50, 10))?;
        editor.add(CurvePoint::new(50, 10))?;

        assert!(editor.undo());
        assert!(!editor.undo());
        assert!(editor.redo());
        assert_eq!(shape(&editor), [(0, 0), (50, 10), (100, 100)]);

        editor.undo();
        editor.add(CurvePoint::new(20, 5))?;
        assert!(!editor.redo());
        Ok(())
    }
}
