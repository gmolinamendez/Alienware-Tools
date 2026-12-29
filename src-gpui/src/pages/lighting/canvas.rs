//! The zone rail and the lights of every device.

use alien_core::{DetectedDevice, DetectedLight, DetectedZone};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::{ActiveTheme as _, Icon, Selectable as _, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, ElementId, SharedString, Window, div};

use super::{Layout, Page, sizes};
use crate::components::explain::explain;
use crate::components::explanations::lighting as texts;
use crate::theme::size::*;

pub fn loading(layout: Layout) -> impl IntoElement {
    let block = || Skeleton::new().h_full();
    div()
        .h_full()
        .flex()
        .gap(layout.gap)
        .child(block().w(layout.rail))
        .child(block().flex_1())
        .child(block().w(layout.inspector))
}

fn panel(cx: &App) -> gpui_kit::Div {
    let theme = cx.theme();
    div()
        .p(SPACE_3)
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.border)
        .bg(theme.group_box)
}

pub(super) fn heading(text: &'static str) -> impl IntoElement {
    div()
        .flex_none()
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .child(text)
}

const UNCHECKED_NAMES: &str =
    "Light names come from a similar model and may be wrong until checked.";

pub(super) fn note(text: impl Into<SharedString>, cx: &App) -> impl IntoElement {
    div()
        .text_size(TYPE_LABEL)
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

impl Page {
    pub(super) fn zone_rail(
        &self,
        layout: Layout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let zones = self.lights.inventory.iter().flat_map(|i| &i.zones);
        let rows: Vec<_> = zones
            .map(|zone| {
                let id = zone.id;
                let selected = self.zone == Some(id);
                let count = zone.light_count;
                let plural = if count == 1 { "light" } else { "lights" };
                let row = Button::new(("zone", u64::from(id)))
                    .label(format!("{} · {count} {plural}", zone.name))
                    .ghost()
                    .large()
                    .h(CONTROL_HEIGHT)
                    .w_full()
                    .selected(selected)
                    .on_click(cx.listener(move |page, _, window, cx| {
                        page.zone = Some(id);
                        page.sync_controls(window, cx);
                        cx.notify();
                    }));
                let line = self
                    .reveals
                    .rail
                    .block(("reveal-zone", u64::from(id)), window, cx)
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .w(sizes::SELECTED_BAR)
                            .h(CONTROL_HEIGHT)
                            .when(selected, |bar| bar.bg(cx.theme().primary)),
                    )
                    .child(div().flex_1().child(explain(
                        ("explain-zone", u64::from(id)),
                        zone.name.clone(),
                        texts::ZONES,
                        row,
                    )));
                if !layout.stacked {
                    return line.into_any_element();
                }
                // The page scrolls too, and one row at a time: the whole list
                // can be taller than the window.
                let stack = &self.reveals.stack;
                let block = stack.block(("reveal-zone-stack", u64::from(id)), window, cx);
                block.flex_none().child(line).into_any_element()
            })
            .collect();
        let empty = rows.is_empty();
        panel(cx)
            .id("zones")
            .debug_selector(|| "zones".into())
            .track_scroll(&self.reveals.rail.scroll)
            .w(layout.rail)
            .flex_none()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .child(heading("Zones"))
            .children(rows)
            .when(empty, |rail| {
                rail.child("No zones")
                    .child(note("Zones cannot be added yet.", cx))
            })
    }

    pub(super) fn light_grid(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let devices = self.lights.inventory.iter().flat_map(|i| &i.devices);
        let can_write = self.can_write;
        let devices: Vec<_> = devices
            .map(|device| device_lights(device, can_write, cx))
            .collect();
        let inventory = self.lights.inventory.as_ref();
        let keyboard_not_found = inventory.is_some_and(|i| i.keyboard_not_found);
        let names_unchecked = inventory.is_some_and(|i| i.names_unchecked);
        let own_group =
            inventory.is_some_and(|i| i.zones.iter().any(|z| z.id == DetectedZone::ALL_LIGHTS));
        let about_zones = if own_group {
            "All lights means every light here but the power button. Colours are not reported."
        } else {
            "The device does not report which lights a zone holds, or their colours."
        };
        panel(cx)
            .id("light-grid")
            .debug_selector(|| "light-grid".into())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .children(devices)
            .when(names_unchecked, |grid| {
                grid.child(note(UNCHECKED_NAMES, cx))
            })
            .when(keyboard_not_found, |grid| grid.child(missing_keyboard(cx)))
            .children(self.can_write.then(|| note(about_zones, cx)))
    }
}

/// One item with no number: a guess could write to some other light.
fn missing_keyboard(cx: &App) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .child(div().child("Keyboard: not found yet"))
        .child(note(
            "Its light number is not known on this model, so the app does not guess one.",
            cx,
        ))
}

fn device_lights(device: &DetectedDevice, can_write: bool, cx: &App) -> impl IntoElement {
    let present = device.is_present();
    let title = if present {
        device.name.clone()
    } else {
        format!("{} (not connected)", device.name)
    };
    div()
        .flex()
        .flex_col()
        .gap(SPACE_2)
        .child(div().child(title))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(sizes::CELL_GAP)
                .when(!present, |cells| cells.opacity(0.45))
                .children(
                    device
                        .lights
                        .iter()
                        .map(|light| explained_cell(device, light, can_write, cx)),
                ),
        )
}

/// The locked light says where it is set. A device that is not connected, or a
/// page without the editor, has no Power button panel to point at.
fn explained_cell(
    device: &DetectedDevice,
    light: &DetectedLight,
    can_write: bool,
    cx: &App,
) -> AnyElement {
    if !(light.power_button && device.is_present()) {
        return cell(light, cx).into_any_element();
    }
    let id = ElementId::NamedInteger(
        "explain-power-light".into(),
        ((device.index as u64) << 8) | u64::from(light.id),
    );
    let cell = div()
        .debug_selector(|| "power-light".into())
        .child(cell(light, cx));
    let text = if can_write {
        texts::POWER_LIGHT
    } else {
        texts::POWER_LIGHT_UNSET
    };
    explain(id, light.name.clone(), text, cell)
        .tab_stop()
        .into_any_element()
}

fn cell(light: &DetectedLight, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .size(sizes::LIGHT_CELL)
        .p(SPACE_1)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.input)
        .text_size(TYPE_LABEL)
        .when(light.power_button, |cell| {
            // The word is left out where the name already says it.
            cell.child(Icon::new(IconName::Lock).size(SPACE_3))
                .when(!light.name.starts_with("Power"), |cell| cell.child("Power"))
        })
        .child(
            div()
                .w_full()
                .text_center()
                .line_clamp(2)
                .child(light.name.clone()),
        )
}
