//! The power button, which is confirmed on its own. The panel is left out
//! when no connected device has one.

use alien_backend::power_button_warning;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::color_picker::ColorPicker;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Window, div};

use super::canvas::{heading, note};
use super::draft::{power_button_devices, power_buttons, power_refusal};
use super::editor::NO_WRITES;
use super::{Layout, Page};
use crate::components::explain::explain;
use crate::components::explanations::lighting as texts;
use crate::components::locked::explained_locked_control;
use crate::theme::size::*;

impl Page {
    pub(super) fn inspector(
        &mut self,
        layout: Layout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let has_power = self
            .lights
            .inventory
            .as_ref()
            .is_some_and(|inventory| !power_buttons(inventory).is_empty());
        if !has_power {
            return None;
        }
        let power = self.power_section(window, cx).into_any_element();
        // Stacked, the whole body scrolls instead of this panel.
        let reveal = if layout.stacked {
            &self.reveals.stack
        } else {
            &self.reveals.inspector
        };
        let power = reveal.block("reveal-power", window, cx).child(power);
        let theme = cx.theme();
        let panel = div()
            .id("inspector")
            .debug_selector(|| "inspector".into())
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
            .child(power);
        Some(panel.into_any_element())
    }

    fn power_section(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let apply = explained_locked_control(
            "apply-power",
            "Apply to power button",
            texts::APPLY_TO_POWER,
            NO_WRITES,
            window,
            cx,
        )
        .into_any_element();
        let devices = self
            .lights
            .inventory
            .as_ref()
            .map(power_button_devices)
            .unwrap_or_default();
        // Version 4 has its own extra sentence, so it wins when several devices
        // have a power button.
        let version = devices
            .iter()
            .filter_map(|device| device.api_version)
            .max_by_key(|&version| version == 4);
        let warning = self
            .power
            .chain()
            .and_then(|chain| power_button_warning(&chain, version).ok());
        let refusal = power_refusal(&devices);
        let plugged = ColorPicker::new(&self.controls.power_ac).label("Plugged in");
        let plugged = explain(
            "explain-power-ac",
            "Plugged in",
            texts::POWER_PLUGGED_IN,
            plugged,
        )
        .above();
        let battery = ColorPicker::new(&self.controls.power_battery).label("On battery");
        let battery = explain(
            "explain-power-battery",
            "On battery",
            texts::POWER_ON_BATTERY,
            battery,
        )
        .above();
        div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .child(heading("Power button"))
            .child(plugged)
            .child(battery)
            .children(warning.map(|text| note(text, cx)))
            .children(refusal.map(|text| note(text, cx)))
            .child(apply)
    }
}
