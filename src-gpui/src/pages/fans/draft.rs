//! The unsaved curves and what is selected. No GPUI and no hardware here.

use std::collections::BTreeMap;

use alien_core::{
    CurveData, CurveEditor, CurveError, CurvePoint, FanCurve, SavedCurve, TemperatureReading,
    highest_boost,
};

/// Boost or temperature change for an arrow key, and with `Shift`.
const STEP: i16 = 1;
const LARGE_STEP: i16 = 5;

#[derive(Default)]
pub struct SensorCurve {
    pub editor: CurveEditor,
    /// Whether this sensor drives the fan. An unused curve is kept.
    pub active: bool,
    /// What discarding goes back to.
    pub(super) start: FanCurve,
    /// The sensor's name when the curve was saved.
    pub(super) name: String,
}

#[derive(Default)]
pub struct Draft {
    /// Keyed by fan, then sensor, both by position.
    pub(super) curves: BTreeMap<(usize, usize), SensorCurve>,
    pub fan: usize,
    /// The sensor whose curve is being edited.
    pub sensor: Option<usize>,
    pub point: usize,
    /// Saved curves that could not be put back.
    pub(super) kept: Vec<SavedCurve>,
}

/// What a key press on the plot asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    SelectPrevious,
    SelectNext,
    SelectFirst,
    SelectLast,
    Move { temperature: i16, boost: i16 },
    Insert,
    Remove,
    Undo,
    Redo,
    Discard,
}

impl Command {
    pub fn from_key(key: &str, control: bool, shift: bool) -> Option<Self> {
        let step = if shift { LARGE_STEP } else { STEP };
        let moved = |temperature, boost| Some(Self::Move { temperature, boost });
        match (key, control) {
            ("left", true) => Some(Self::SelectPrevious),
            ("right", true) => Some(Self::SelectNext),
            ("z", true) => Some(Self::Undo),
            ("y", true) => Some(Self::Redo),
            ("home", false) => Some(Self::SelectFirst),
            ("end", false) => Some(Self::SelectLast),
            ("left", false) => moved(-step, 0),
            ("right", false) => moved(step, 0),
            ("up", false) => moved(0, step),
            ("down", false) => moved(0, -step),
            ("insert", false) => Some(Self::Insert),
            ("delete", false) => Some(Self::Remove),
            ("escape", false) => Some(Self::Discard),
            _ => None,
        }
    }
}

/// Why a command did nothing, in words for the page.
pub type Refusal = &'static str;

impl Draft {
    pub fn select_fan(&mut self, fan: usize) {
        self.fan = fan;
        self.point = 0;
        self.sensor = self.first_active();
    }

    fn first_active(&self) -> Option<usize> {
        let first = self.active_sensors().next();
        first.map(|(sensor, _)| sensor)
    }

    /// Makes `sensor` drive the selected fan, or stops it doing so.
    pub fn set_active(&mut self, sensor: usize, active: bool) {
        self.curves.entry((self.fan, sensor)).or_default().active = active;
        if active {
            self.sensor = Some(sensor);
        } else if self.sensor == Some(sensor) {
            self.sensor = self.first_active();
        }
        self.point = 0;
    }

    pub fn is_active(&self, sensor: usize) -> bool {
        self.curves
            .get(&(self.fan, sensor))
            .is_some_and(|curve| curve.active)
    }

    /// Curves of the selected fan that are in use, by sensor.
    pub fn active_sensors(&self) -> impl Iterator<Item = (usize, &FanCurve)> {
        self.curves
            .range((self.fan, 0)..=(self.fan, usize::MAX))
            .filter(|(_, curve)| curve.active)
            .map(|(&(_, sensor), curve)| (sensor, curve.editor.curve()))
    }

    /// Every curve in use, as the fan loop is asked to follow it.
    pub fn saved(&self, sensors: &[TemperatureReading]) -> Vec<SavedCurve> {
        self.curves
            .iter()
            .filter(|(_, curve)| curve.active)
            .filter_map(|(&(fan, sensor), curve)| {
                Some(SavedCurve {
                    fan,
                    sensor,
                    sensor_name: sensors.get(sensor)?.name.clone(),
                    curve: CurveData::Usable(curve.editor.curve().clone()),
                })
            })
            .collect()
    }

    pub fn curve(&self) -> Option<&FanCurve> {
        let curve = self.curves.get(&(self.fan, self.sensor?))?;
        curve.active.then(|| curve.editor.curve())
    }

    pub fn editor(&mut self) -> Option<&mut CurveEditor> {
        let curve = self.curves.get_mut(&(self.fan, self.sensor?))?;
        curve.active.then_some(&mut curve.editor)
    }

    /// The boost the active curves ask for: the highest one wins. A sensor
    /// without a reading makes the answer unknown, never lower.
    pub fn demanded_boost(&self, temperature_of: impl Fn(usize) -> Option<u8>) -> Option<u8> {
        let readings: Option<Vec<_>> = self
            .active_sensors()
            .map(|(sensor, curve)| temperature_of(sensor).map(|degrees| (curve, degrees)))
            .collect();
        highest_boost(readings?)
    }

    /// Adds a point or changes the boost of the one at that temperature.
    pub fn add(&mut self, point: CurvePoint) -> Result<(), Refusal> {
        let editor = self.editor().ok_or(NO_CURVE)?;
        self.point = editor.add(point).map_err(describe)?;
        Ok(())
    }

    pub fn move_to(&mut self, index: usize, target: CurvePoint) -> Result<(), Refusal> {
        let editor = self.editor().ok_or(NO_CURVE)?;
        editor.move_point(index, target).map_err(describe)?;
        self.point = index;
        Ok(())
    }

    pub fn remove(&mut self, index: usize) -> Result<(), Refusal> {
        let editor = self.editor().ok_or(NO_CURVE)?;
        editor.remove(index).map_err(describe)?;
        self.point = index.saturating_sub(1);
        Ok(())
    }

    /// Puts the selected curve back to how it started.
    pub fn discard(&mut self) {
        let Some(place) = self.sensor.map(|sensor| (self.fan, sensor)) else {
            return;
        };
        if let Some(curve) = self.curves.get_mut(&place).filter(|curve| curve.active) {
            curve.editor = CurveEditor::new(curve.start.clone());
            self.point = 0;
        }
    }

    fn step_history(&mut self, command: Command) -> Result<(), Refusal> {
        let selected = self.point;
        let editor = self.editor().ok_or(NO_CURVE)?;
        let changed = if command == Command::Undo {
            editor.undo()
        } else {
            editor.redo()
        };
        let count = editor.curve().points().len();
        self.point = selected.min(count.saturating_sub(1));
        if changed {
            Ok(())
        } else {
            Err("There is nothing more to undo or redo.")
        }
    }

    /// Runs a command. `Discard` is left to the page, which asks first.
    pub fn run(&mut self, command: Command) -> Result<(), Refusal> {
        let selected = self.point;
        let curve = self.curve().ok_or(NO_CURVE)?;
        let last = curve.points().len().saturating_sub(1);
        match command {
            Command::SelectPrevious => self.point = selected.saturating_sub(1),
            Command::SelectNext => self.point = (selected + 1).min(last),
            Command::SelectFirst => self.point = 0,
            Command::SelectLast => self.point = last,
            Command::Move { temperature, boost } => {
                let point = *curve.points().get(selected).ok_or(NO_CURVE)?;
                let target = CurvePoint::new(
                    offset(point.temperature, temperature),
                    offset(point.boost, boost),
                );
                return self.move_to(selected, target);
            }
            Command::Insert => {
                let editor = self.editor().ok_or(NO_CURVE)?;
                match editor.insert_after(selected).map_err(describe)? {
                    Some(index) => self.point = index,
                    None => return Err("There is no room for a point here."),
                }
            }
            Command::Remove => return self.remove(selected),
            Command::Undo | Command::Redo => return self.step_history(command),
            Command::Discard => {}
        }
        Ok(())
    }
}

const NO_CURVE: Refusal = "Select a sensor to create a curve";

fn offset(value: u8, by: i16) -> u8 {
    u8::try_from((i16::from(value) + by).clamp(0, 100)).unwrap_or(value)
}

fn describe(error: CurveError) -> Refusal {
    match error {
        CurveError::EndpointFixed => "The first and last points cannot be removed.",
        CurveError::OutOfRange(_) => "Temperature and boost must be 0 to 100.",
        _ => "That change is not possible.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> Draft {
        let mut draft = Draft::default();
        draft.set_active(0, true);
        draft
    }

    #[test]
    fn keys_move_insert_and_remove_points() {
        let mut draft = draft();
        assert_eq!(draft.run(Command::Insert), Ok(()));
        assert_eq!(
            draft.run(Command::Move {
                temperature: 5,
                boost: -5
            }),
            Ok(())
        );
        let points = draft.curve().map(|curve| curve.points().to_vec());
        assert_eq!(
            points.and_then(|points| points.get(1).copied()),
            Some(CurvePoint::new(55, 45))
        );
        assert_eq!(draft.run(Command::Remove), Ok(()));
        assert!(
            draft.run(Command::Remove).is_err(),
            "an endpoint was removed"
        );
    }

    #[test]
    fn an_unused_curve_is_kept_but_not_counted() {
        let mut draft = draft();
        assert_eq!(draft.add(CurvePoint::new(40, 90)), Ok(()));
        draft.set_active(0, false);
        assert_eq!(draft.demanded_boost(|_| Some(40)), None);
        draft.set_active(0, true);
        assert_eq!(draft.demanded_boost(|_| Some(40)), Some(90));
    }

    #[test]
    fn an_unreadable_sensor_is_never_left_out() {
        let mut draft = draft();
        draft.set_active(1, true);
        assert_eq!(
            draft.demanded_boost(|sensor| (sensor == 0).then_some(50)),
            None
        );
    }
}
