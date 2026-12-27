//! The fan loop needs a curve for every fan: copying one fan's curves to the
//! others, and naming the fans that still have none.

use alien_core::{FanCurve, FanReading};
use gpui_kit::{App, Context, Window};

use super::Page;
use super::draft::Draft;
use crate::components::confirm::{Confirmation, confirm};

impl Draft {
    /// Whether any sensor drives this fan.
    fn has_curve(&self, fan: usize) -> bool {
        self.curves
            .range((fan, 0)..=(fan, usize::MAX))
            .any(|(_, curve)| curve.active)
    }

    /// The other fans where copying would change or switch off an edited curve.
    fn overwritten_by_copy(&self, fans: usize) -> Vec<usize> {
        let untouched = FanCurve::default();
        let loses_work = |fan: usize| {
            self.curves
                .range((fan, 0)..=(fan, usize::MAX))
                .filter(|(_, target)| *target.editor.curve() != untouched)
                .any(
                    |(&(_, sensor), target)| match self.curves.get(&(self.fan, sensor)) {
                        Some(source) if source.active => {
                            source.editor.curve() != target.editor.curve()
                        }
                        _ => target.active,
                    },
                )
        };
        (0..fans)
            .filter(|&fan| fan != self.fan && loses_work(fan))
            .collect()
    }

    /// Gives every other fan the sensors and curves that drive the selected
    /// one. Each curve is one undo step; switched off curves are kept.
    fn copy_to_all(&mut self, fans: usize) {
        let source: Vec<_> = self
            .active_sensors()
            .map(|(sensor, curve)| (sensor, curve.clone()))
            .collect();
        for fan in (0..fans).filter(|&fan| fan != self.fan) {
            for (_, target) in self.curves.range_mut((fan, 0)..=(fan, usize::MAX)) {
                target.active = false;
            }
            for (sensor, curve) in &source {
                let target = self.curves.entry((fan, *sensor)).or_default();
                target.editor.replace(curve);
                target.active = true;
            }
        }
    }
}

/// Names the fans without a curve. `None` when every fan has one, and also
/// before the first curve, when there is nothing to start yet.
pub fn missing_curves(draft: &Draft, fans: &[FanReading]) -> Option<String> {
    let without: Vec<_> = fans
        .iter()
        .enumerate()
        .filter(|&(position, _)| !draft.has_curve(position))
        .map(|(_, fan)| fan.name())
        .collect();
    if without.len() == fans.len() || without.is_empty() {
        return None;
    }
    let verb = if without.len() == 1 { "needs" } else { "need" };
    Some(format!("{} {verb} a curve first.", listed(&without)))
}

/// "A", "A and B" or "A, B and C".
fn listed(names: &[String]) -> String {
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        Some((last, _)) => last.clone(),
        None => String::new(),
    }
}

impl Page {
    /// Copies at once, or asks first when edited curves would be replaced.
    pub(super) fn use_for_all_fans(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(data) = self.data.clone() else {
            return;
        };
        let fans = &data.snapshot.fans;
        let count = fans.len();
        let names: Vec<_> = self
            .draft
            .overwritten_by_copy(count)
            .into_iter()
            .filter_map(|fan| Some(fans.get(fan)?.name()))
            .collect();
        if names.is_empty() {
            self.draft.copy_to_all(count);
            self.after_edit(Ok(()), window, cx);
            return;
        }
        let change = format!(
            "Edited curves are replaced or switched off on {}.",
            listed(&names)
        );
        let confirmation = Confirmation {
            title: "Use this curve for all fans".into(),
            changes: vec![change.into()],
            action: "Use for all fans".into(),
            destructive: true,
        };
        let page = cx.entity();
        let copy = move |window: &mut Window, cx: &mut App| {
            page.update(cx, |page, cx| {
                page.draft.copy_to_all(count);
                page.after_edit(Ok(()), window, cx);
            });
        };
        confirm(confirmation, copy, window, cx);
    }
}

#[cfg(test)]
mod tests;
