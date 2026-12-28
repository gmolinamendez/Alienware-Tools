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
    /// Fan and sensor, where the file says.
    place: Option<(usize, usize)>,
    pub(super) line: String,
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
        for entry in saved {
            let fan = fans.get(entry.fan).map(FanReading::name);
            let sensor = sensors.get(entry.sensor);
            let same_sensor = sensor.is_some_and(|sensor| sensor.name == entry.sensor_name);
            let problem = match (&entry.curve, fan) {
                (CurveData::Usable(curve), Some(_)) if same_sensor => {
                    let target = self.curves.entry((entry.fan, entry.sensor)).or_default();
                    target.editor = CurveEditor::new(curve.clone());
                    target.start = curve.clone();
                    target.name.clone_from(&entry.sensor_name);
                    target.active = true;
                    continue;
                }
                (CurveData::Refused { .. }, Some(fan)) => format!(
                    "The saved curve for {fan} and {} is damaged and was not loaded.",
                    entry.sensor_name
                ),
                _ => format!(
                    "A saved curve for {} was not loaded: its fan or sensor is not where it was.",
                    entry.sensor_name
                ),
            };
            problems.push(Problem {
                place: Some((entry.fan, entry.sensor)),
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
        let replaced = |kept: &SavedCurve| {
            self.curves
                .get(&(kept.fan, kept.sensor))
                .is_some_and(|curve| curve.active)
        };
        let kept = self.kept.iter().filter(|kept| !replaced(kept));
        curves.extend(kept.cloned());
        curves
    }
}

impl Draft {
    /// Whether a new curve has not yet taken this one's place.
    pub(super) fn still_stands(&self, problem: &Problem) -> bool {
        let curve = problem.place.and_then(|place| self.curves.get(&place));
        !curve.is_some_and(|curve| curve.active)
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
        let lost = lost_line(lost).map(|line| Problem { place: None, line });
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
        let lines = self.not_restored.iter();
        let lines: Vec<_> = lines
            .filter(|problem| self.draft.still_stands(problem))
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
