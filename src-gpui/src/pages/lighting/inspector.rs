//! Zone settings and the power button, which is confirmed on its own.

use gpui_kit::component::color_picker::ColorPicker;
use gpui_kit::component::select::Select;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Window, div};

use super::canvas::{heading, note};
use super::draft::power_buttons;
use super::editor::NO_WRITES;
use super::{Layout, Page};
use crate::components::locked::locked_control;
use crate::theme::size::*;

impl Page {
    pub(super) fn inspector(
        &mut self,
        layout: Layout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let has_power = self
            .lights
            .inventory
            .as_ref()
            .is_some_and(|inventory| !power_buttons(inventory).is_empty());
        let power = has_power.then(|| self.power_section(window, cx).into_any_element());
        let zone = self
            .zone_draft()
            .map(|_| self.zone_section(cx).into_any_element());
        // Stacked, the whole body scrolls instead of this panel.
        let reveal = if layout.stacked {
            &self.reveals.stack
        } else {
            &self.reveals.inspector
        };
        let zone = zone.map(|zone| reveal.block("reveal-gauge", window, cx).child(zone));
        let power = power.map(|power| reveal.block("reveal-power", window, cx).child(power));
        let theme = cx.theme();
        div()
            .id("inspector")
            .track_scroll(&self.reveals.inspector.scroll)
            .when(!layout.stacked, |panel| {
                panel.w(layout.inspector).flex_none().overflow_y_scroll()
            })
            .p(SPACE_3)
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.group_box)
            .flex()
            .flex_col()
            .gap(SPACE_4)
            .children(zone)
            .children(power)
    }

    fn zone_section(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let draft = self.zone_draft().unwrap_or_default();
        let toggle = |id: &'static str, label: &'static str, on: bool| {
            Switch::new(id).label(label).checked(on)
        };
        div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .child(heading("Gauge"))
            .child(
                Select::new(&self.controls.gauge)
                    .large()
                    .accessibility_label("Gauge type"),
            )
            .child(
                toggle("reverse", "Reverse", draft.reverse).on_click(cx.listener(
                    |page, &on: &bool, _, cx| page.edit_zone(cx, |draft| draft.reverse = on),
                )),
            )
            .child(
                toggle("gradient", "Gradient", draft.gradient).on_click(cx.listener(
                    |page, &on: &bool, _, cx| page.edit_zone(cx, |draft| draft.gradient = on),
                )),
            )
            .child(note(
                "A chain holds 1 to 9 actions. Speed and length run from 0 to 255.",
                cx,
            ))
    }

    fn power_section(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let apply = locked_control(
            "apply-power",
            "Apply to power button",
            NO_WRITES,
            window,
            cx,
        )
        .into_any_element();
        div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .child(heading("Power button"))
            .child(note(
                "Stored in the device. It is confirmed on its own and never changed with a zone.",
                cx,
            ))
            .child(ColorPicker::new(&self.controls.power_ac).label("On AC"))
            .child(ColorPicker::new(&self.controls.power_battery).label("On battery"))
            .children(self.power.changes().map(|line| note(line, cx)))
            .child(apply)
    }
}
