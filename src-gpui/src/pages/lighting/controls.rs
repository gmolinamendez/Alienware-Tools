//! The library controls of the page, kept in step with the drafts.

use alien_core::{EffectAction, EffectLength, EffectSpeed, Rgb};
use gpui_kit::component::IndexPath;
use gpui_kit::component::color_picker::{ColorPickerEvent, ColorPickerState};
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Hsla, Rgba, SharedString, Subscription, Window};

use super::Page;
use super::draft::{EFFECTS, GAUGES, new_action};
use crate::components::slider_field::{DraftChanged, SliderField};

type Choice = Entity<SelectState<Vec<SharedString>>>;

/// The tool keeps the length in one byte as `length * 50`, so a longer one
/// would be refused.
const MAX_LENGTH: i32 = 5;

pub struct Controls {
    /// Which action of the chain is being edited.
    pub action: Choice,
    pub effect: Choice,
    pub gauge: Choice,
    pub colour: Entity<ColorPickerState>,
    pub speed: Entity<SliderField>,
    pub length: Entity<SliderField>,
    pub power_ac: Entity<ColorPickerState>,
    pub power_battery: Entity<ColorPickerState>,
    _subscriptions: Vec<Subscription>,
}

impl Controls {
    pub fn new(window: &mut Window, cx: &mut Context<Page>) -> Self {
        let mut choice = |names: Vec<SharedString>, cx: &mut Context<Page>| {
            cx.new(|cx| SelectState::new(names, Some(IndexPath::default()), window, cx))
        };
        let action = choice(Vec::new(), cx);
        let effect = choice(EFFECTS.iter().map(|(_, name)| (*name).into()).collect(), cx);
        let gauge = choice(GAUGES.iter().map(|&name| name.into()).collect(), cx);
        let white = to_hsla(new_action().colour);
        let mut picker = |cx: &mut Context<Page>| {
            cx.new(|cx| ColorPickerState::new(window, cx).default_value(white))
        };
        let (colour, power_ac, power_battery) = (picker(cx), picker(cx), picker(cx));
        let mut slider = |label: &'static str, max: i32, cx: &mut Context<Page>| {
            cx.new(|cx| SliderField::new(label, "", (0, max), 0, window, cx))
        };
        let speed = slider("Speed", u8::MAX.into(), cx);
        let length = slider("Length", MAX_LENGTH, cx);

        let subscriptions = vec![
            cx.subscribe_in(
                &action,
                window,
                |page, state, _: &SelectEvent<_>, window, cx| {
                    if let Some(index) = state.read(cx).selected_index(cx) {
                        page.change_chain(window, cx, |chain| chain.select(index.row));
                    }
                },
            ),
            cx.subscribe_in(
                &effect,
                window,
                |page, state, _: &SelectEvent<_>, window, cx| {
                    let index = state.read(cx).selected_index(cx).map(|index| index.row);
                    if let Some(&(effect, _)) = index.and_then(|index| EFFECTS.get(index)) {
                        page.edit_action(cx, |action| action.effect = effect);
                        // The action menu names the effect of each action.
                        page.sync_controls(window, cx);
                    }
                },
            ),
            cx.subscribe_in(&gauge, window, |page, state, _: &SelectEvent<_>, _, cx| {
                if let Some(index) = state.read(cx).selected_index(cx) {
                    page.edit_zone(cx, |draft| draft.gauge = index.row);
                }
            }),
            cx.subscribe_in(&colour, window, |page, picker, event, window, cx| {
                if let Some(colour) = picked(picker, event, window, cx) {
                    page.edit_action(cx, |action| action.colour = colour);
                }
            }),
            cx.subscribe_in(&power_ac, window, |page, picker, event, window, cx| {
                if let Some(colour) = picked(picker, event, window, cx) {
                    page.power.ac.colour = colour;
                    cx.notify();
                }
            }),
            cx.subscribe_in(&power_battery, window, |page, picker, event, window, cx| {
                if let Some(colour) = picked(picker, event, window, cx) {
                    page.power.battery.colour = colour;
                    cx.notify();
                }
            }),
            cx.subscribe_in(&speed, window, |page, field, _: &DraftChanged, _, cx| {
                let speed = EffectSpeed(byte(field.read(cx).value()));
                page.edit_zone(cx, |draft| draft.chain.set_speed(speed));
            }),
            cx.subscribe_in(&length, window, |page, field, _: &DraftChanged, _, cx| {
                let length = EffectLength(byte(field.read(cx).value()));
                page.edit_zone(cx, |draft| draft.chain.set_length(length));
            }),
        ];
        Self {
            action,
            effect,
            gauge,
            colour,
            speed,
            length,
            power_ac,
            power_battery,
            _subscriptions: subscriptions,
        }
    }
}

impl Page {
    pub(super) fn edit_zone(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut super::draft::ZoneDraft),
    ) {
        if let Some(zone) = self.zone {
            change(self.drafts.entry(zone).or_default());
            cx.notify();
        }
    }

    fn edit_action(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut EffectAction)) {
        self.edit_zone(cx, |draft| draft.chain.edit(change));
    }

    /// Shows the selected action and zone in the controls.
    pub(super) fn sync_controls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let draft = self.zone_draft().unwrap_or_default();
        let action = draft.chain.selected();
        let effect = EFFECTS
            .iter()
            .position(|(effect, _)| *effect == action.effect);
        let controls = &self.controls;
        let entries: Vec<SharedString> = draft
            .chain
            .menu_entries()
            .into_iter()
            .map(SharedString::from)
            .collect();
        controls.action.update(cx, |state, cx| {
            state.set_items(entries, window, cx);
        });
        for (state, row) in [
            (&controls.action, draft.chain.selected_index()),
            (&controls.effect, effect.unwrap_or(0)),
            (&controls.gauge, draft.gauge),
        ] {
            state.update(cx, |state, cx| {
                state.set_selected_index(Some(IndexPath::new(row)), window, cx);
            });
        }
        controls.colour.update(cx, |picker, cx| {
            picker.set_value(to_hsla(action.colour), window, cx);
        });
        for (field, value) in [
            (&controls.speed, action.speed.0),
            (&controls.length, action.length.0),
        ] {
            field.update(cx, |field, cx| {
                // Both, so that no mark claims to show what the light has now.
                field.set_value(value.into(), window, cx);
                field.set_applied(value.into(), window, cx);
            });
        }
    }
}

/// The picked colour. The lights have no transparency, so the picker is made
/// opaque too: its swatch must show what would be sent.
fn picked(
    picker: &Entity<ColorPickerState>,
    event: &ColorPickerEvent,
    window: &mut Window,
    cx: &mut Context<Page>,
) -> Option<Rgb> {
    let ColorPickerEvent::Change(colour) = event;
    let colour = (*colour)?;
    if colour.a < 1. {
        let opaque = Hsla { a: 1., ..colour };
        picker.update(cx, |picker, cx| picker.set_value(opaque, window, cx));
    }
    Some(to_rgb(colour))
}

fn byte(value: i32) -> u8 {
    u8::try_from(value.clamp(0, 255)).unwrap_or(u8::MAX)
}

fn to_hsla(colour: Rgb) -> Hsla {
    let channel = |value| f32::from(value) / 255.;
    Rgba {
        r: channel(colour.red),
        g: channel(colour.green),
        b: channel(colour.blue),
        a: 1.,
    }
    .into()
}

fn to_rgb(colour: Hsla) -> Rgb {
    let colour = Rgba::from(colour);
    let channel = |value: f32| (value.clamp(0., 1.) * 255.).round() as u8;
    Rgb {
        red: channel(colour.r),
        green: channel(colour.g),
        blue: channel(colour.b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_survive_the_picker_round_trip() {
        for red in (0..=255).step_by(15) {
            let colour = Rgb {
                red,
                green: 255 - red,
                blue: 128,
            };
            assert_eq!(to_rgb(to_hsla(colour)), colour);
        }
    }
}
