//! Curves between runs: putting the saved ones back into the draft, and what
//! the draft asks to have saved. Nothing here writes to the hardware.

use alien_core::{CurveData, CurveEditor, FanCurve, FanReading, SavedCurve, TemperatureReading};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Window, div};

use super::Page;
use super::draft::Draft;
use crate::service::{self, Request};
use crate::theme::size::*;

/// Something saved that the page could not put back.
pub(super) struct Problem {
    /// The curve as saved, where the file says which it is.
    entry: Option<SavedCurve>,
    pub(super) line: String,
}

/// Where the sensor of a saved curve is now: at its old position, or wherever
/// else the one sensor of that name is.
fn position_of(entry: &SavedCurve, sensors: &[TemperatureReading]) -> Option<usize> {
    let named = |sensor: &TemperatureReading| sensor.name == entry.sensor_name;
    if sensors.get(entry.sensor).is_some_and(named) {
        return Some(entry.sensor);
    }
    let mut found = sensors
        .iter()
        .enumerate()
        .filter(|(_, sensor)| named(sensor));
    let (position, _) = found.next()?;
    found.next().is_none().then_some(position)
}

impl Draft {
    /// Puts each saved curve where it was, and says what could not be put back.
    /// Such a curve is kept, so that saving another does not lose it.
    pub(super) fn restore(
        &mut self,
        saved: &[SavedCurve],
        fans: &[FanReading],
        sensors: &[TemperatureReading],
    ) -> Vec<Problem> {
        let mut problems = Vec::new();
        // Those still in their place go first, so that a moved one cannot take it.
        let moved = |entry: &&SavedCurve| position_of(entry, sensors) != Some(entry.sensor);
        let ordered = saved.iter().filter(|entry| !moved(entry));
        for entry in ordered.chain(saved.iter().filter(moved)) {
            let fan = fans.get(entry.fan).map(FanReading::name);
            let free = position_of(entry, sensors).filter(|&sensor| {
                let taken = self.curves.get(&(entry.fan, sensor));
                !taken.is_some_and(|curve| curve.active)
            });
            let problem = match (&entry.curve, fan, free) {
                (CurveData::Usable(curve), Some(_), Some(sensor)) => {
                    let target = self.curves.entry((entry.fan, sensor)).or_default();
                    target.editor = CurveEditor::new(curve.clone());
                    target.start = curve.clone();
                    target.name.clone_from(&entry.sensor_name);
                    target.active = true;
                    continue;
                }
                (CurveData::Refused { .. }, Some(fan), _) => format!(
                    "The saved curve for {fan} and {} is damaged and was not loaded.",
                    entry.sensor_name
                ),
                _ => format!(
                    "A saved curve for {} was not loaded: its fan or sensor is not where it was.",
                    entry.sensor_name
                ),
            };
            problems.push(Problem {
                entry: Some(entry.clone()),
                line: problem,
            });
            self.kept.push(entry.clone());
        }
        self.select_fan(self.fan);
        problems
    }

    /// Every curve in use, and the kept ones that no curve has replaced.
    pub(super) fn to_keep(&self, sensors: &[TemperatureReading]) -> Vec<SavedCurve> {
        let mut curves: Vec<_> = self
            .curves
            .iter()
            .filter(|(_, curve)| curve.active)
            .map(|(&(fan, sensor), curve)| SavedCurve {
                fan,
                sensor,
                // A reading without the sensor must not lose its curve.
                sensor_name: sensors
                    .get(sensor)
                    .map_or_else(|| curve.name.clone(), |sensor| sensor.name.clone()),
                curve: CurveData::Usable(curve.editor.curve().clone()),
            })
            .collect();
        for kept in &self.kept {
            if self.replaced(kept, sensors) {
                continue;
            }
            let mut kept = kept.clone();
            let taken = |sensor| {
                curves
                    .iter()
                    .any(|other: &SavedCurve| (other.fan, other.sensor) == (kept.fan, sensor))
            };
            // Another sensor has its place now. It is found again by its name,
            // so it moves past the sensors rather than be lost.
            if taken(kept.sensor) {
                let mut free = sensors.len();
                while taken(free) {
                    free += 1;
                }
                kept.sensor = free;
            }
            curves.push(kept);
        }
        curves
    }

    /// Whether a curve in use is for the same fan and sensor as this one.
    fn replaced(&self, kept: &SavedCurve, sensors: &[TemperatureReading]) -> bool {
        let place = position_of(kept, sensors);
        place.is_some_and(|sensor| {
            let curve = self.curves.get(&(kept.fan, sensor));
            curve.is_some_and(|curve| curve.active)
        })
    }

    /// Whether a new curve has not yet taken this one's place.
    pub(super) fn still_stands(&self, problem: &Problem, sensors: &[TemperatureReading]) -> bool {
        let entry = problem.entry.as_ref();
        !entry.is_some_and(|entry| self.replaced(entry, sensors))
    }

    /// Whether an edited curve is switched off, and so will not be saved.
    pub(super) fn drops_work(&self) -> bool {
        let untouched = FanCurve::default();
        self.curves
            .values()
            .any(|curve| !curve.active && *curve.editor.curve() != untouched)
    }
}

impl Page {
    /// Puts the saved curves into the draft, once, when both they and a reading
    /// are there. Nothing is sent to the hardware.
    pub(super) fn restore_curves(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(data) = self.data.clone().filter(|_| !self.restored) else {
            return;
        };
        let (fans, sensors) = (&data.snapshot.fans, &data.snapshot.temperatures);
        let state = service::state(cx);
        let config = state.read(cx).config();
        if config.loading() || fans.is_empty() || sensors.is_empty() {
            return;
        }
        let saved = config.config().shared_fans.curves().to_vec();
        let lost = config.lost_curves();
        self.not_restored = self.draft.restore(&saved, fans, sensors);
        let lost = lost_line(lost).map(|line| Problem { entry: None, line });
        self.not_restored.extend(lost);
        self.restored = true;
        self.sync_table(window, cx);
    }

    /// Asks for the curves as they now are to be saved.
    pub(super) fn keep_curves(&self, cx: &mut Context<Self>) {
        // Before the saved ones are in the draft, saving would drop them.
        let Some(data) = self.data.as_ref().filter(|_| self.restored) else {
            return;
        };
        let curves = self.draft.to_keep(&data.snapshot.temperatures);
        service::send(Request::ChangeCurves(curves), cx);
    }

    /// What was saved and could not be loaded. In view with Custom closed too.
    pub(super) fn restore_problems(&self, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let warning = cx.theme().warning;
        let sensors = self
            .data
            .as_ref()
            .map_or(&[][..], |data| &data.snapshot.temperatures);
        let lines = self.not_restored.iter();
        let lines: Vec<_> = lines
            .filter(|problem| self.draft.still_stands(problem, sensors))
            .map(|problem| div().text_color(warning).child(problem.line.clone()))
            .collect();
        (!lines.is_empty()).then(|| {
            div()
                .debug_selector(|| "curves-not-restored".into())
                .flex()
                .flex_col()
                .gap(SPACE_1)
                .children(lines)
        })
    }
}

/// Damaged beyond naming: the file does not say which fan or sensor.
fn lost_line(lost: usize) -> Option<String> {
    let kept = "A copy of the old settings file is kept when the app saves.";
    match lost {
        0 => None,
        1 => Some(format!(
            "1 saved curve was damaged and was not loaded. {kept}"
        )),
        more => Some(format!(
            "{more} saved curves were damaged and were not loaded. {kept}"
        )),
    }
}

#[cfg(test)]
mod tests;
