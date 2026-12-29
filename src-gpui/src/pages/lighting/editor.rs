//! The strip under the grid: the colour of the selected zone and, under
//! "Effects", the steps of its chain.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::color_picker::ColorPicker;
use gpui_kit::component::select::Select;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Window, div};

use super::canvas::{heading, note};
use super::draft::{ChainDraft, zone_refusal};
use super::{Layout, Page, sizes};
use crate::components::button::secondary_button;
use crate::components::explain::explain;
use crate::components::explanations::lighting as texts;
use crate::components::locked::explained_locked_control;
use crate::theme::size::*;

pub(super) const NO_WRITES: &str = "Changing the lights is not available yet.";

impl Page {
    pub(super) fn strip(
        &mut self,
        layout: Layout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let apply = explained_locked_control(
            "apply-zone",
            "Apply to zone",
            texts::APPLY_TO_ZONE,
            NO_WRITES,
            window,
            cx,
        )
        .into_any_element();
        let draft = self.zone_draft();
        let refusal = draft.as_ref().and_then(|draft| {
            let inventory = self.lights.inventory.as_ref()?;
            zone_refusal(inventory, draft)
        });
        let body = draft.map(|chain| self.zone_editor(&chain, window, cx).into_any_element());
        let reveal = &self.reveals.strip;
        let header = reveal.block("reveal-apply", window, cx);
        let refusal = refusal.map(|reason| note(reason, cx));
        let theme = cx.theme();
        div()
            .id("editor-strip")
            .debug_selector(|| "editor-strip".into())
            .track_scroll(&reveal.scroll)
            // Closed, the strip is as tall as its two rows.
            .when(self.effects_open, |strip| strip.h(layout.strip))
            .flex_none()
            .overflow_y_scroll()
            .p(SPACE_3)
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.group_box)
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .child(
                header
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(SPACE_3)
                    .child(heading("Colour"))
                    .child(apply),
            )
            // Below the button: beside it, this line would be squeezed to
            // nothing.
            .children(refusal)
            .map(|strip| match body {
                Some(body) => strip.child(body),
                None => strip.child(note("Select a zone to choose its colour.", cx)),
            })
    }

    fn zone_editor(
        &self,
        chain: &ChainDraft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.effects_open;
        let chevron = if open {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let toggle = secondary_button("effects-toggle", "Effects", cx)
            .icon(chevron)
            .on_click(cx.listener(|page, _, window, cx| page.toggle_effects(window, cx)));
        let toggle = explain("explain-effects", "Effects", texts::EFFECTS_TOGGLE, toggle);
        let colour = ColorPicker::new(&self.controls.colour).label("Colour");
        // Above, where it does not cover the open picker.
        let colour = explain("explain-colour", "Colour", texts::ZONE_COLOUR, colour).above();
        let row = self.reveals.strip.block("reveal-colour", window, cx);
        // Closed, the steps are out of sight, so say that Apply would send them.
        let hidden = (!open).then(|| chain.hidden_effects()).flatten();
        let editor = open.then(|| self.chain_editor(chain, window, cx).into_any_element());
        div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .child(
                row.flex()
                    .items_center()
                    .justify_between()
                    .gap(SPACE_3)
                    .child(colour)
                    .child(
                        div()
                            .debug_selector(|| "effects-toggle".into())
                            .child(toggle),
                    ),
            )
            .children(hidden.map(|text| note(text, cx)))
            .children(editor)
    }

    fn chain_editor(
        &self,
        chain: &ChainDraft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let add: Button = secondary_button("action-add", "Add step", cx)
            .disabled(!chain.can_add())
            .on_click(cx.listener(|page, _, window, cx| {
                page.change_chain(window, cx, ChainDraft::add);
            }));
        let remove: Button = secondary_button("action-remove", "Remove step", cx)
            .disabled(!chain.can_remove())
            .on_click(cx.listener(|page, _, window, cx| {
                page.change_chain(window, cx, ChainDraft::remove);
            }));
        let add = explain("explain-add-step", "Add step", texts::ADD_STEP, add);
        let remove = explain(
            "explain-remove-step",
            "Remove step",
            texts::REMOVE_STEP,
            remove,
        );
        let controls = &self.controls;
        let step = Select::new(&controls.action)
            .large()
            .accessibility_label("Step to edit");
        // Both menus: above, where the text does not cover the open list.
        let step = explain("explain-step", "Step to edit", texts::STEP, step).above();
        let choice = Select::new(&controls.effect)
            .large()
            .accessibility_label("Effect");
        let choice = explain("explain-effect", "Effect", texts::EFFECT, choice).above();
        let speed = controls.speed.clone();
        let speed = explain("explain-speed", "Speed", texts::SPEED, speed);
        let length = controls.length.clone();
        let length = explain("explain-length", "Length", texts::LENGTH, length);
        let reveal = &self.reveals.strip;
        let actions = reveal.block("reveal-actions", window, cx);
        let effect = reveal.block("reveal-effect", window, cx);
        let timing = reveal.block("reveal-timing", window, cx);
        div()
            .debug_selector(|| "effects".into())
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .child(
                actions
                    .flex()
                    .items_center()
                    .gap(SPACE_2)
                    .child(div().w(sizes::ACTION_MENU_WIDTH).child(step))
                    .child(add)
                    .child(remove),
            )
            .child(
                effect
                    .w(sizes::SELECT_WIDTH)
                    .flex()
                    .flex_col()
                    .gap(SPACE_1)
                    .child("Effect")
                    .child(choice),
            )
            .when(chain.is_timed(), |editor| {
                editor.child(
                    timing
                        .flex()
                        .gap(SPACE_4)
                        .child(div().flex_1().min_w_0().child(speed))
                        .child(div().flex_1().min_w_0().child(length)),
                )
            })
    }

    /// Closed, only the colour shows, and it is that of the first step.
    fn toggle_effects(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.effects_open = !self.effects_open;
        if !self.effects_open {
            for draft in self.drafts.values_mut() {
                draft.select(0);
            }
            self.sync_controls(window, cx);
        }
        cx.notify();
    }

    pub(super) fn change_chain(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut ChainDraft),
    ) {
        self.edit_zone(cx, change);
        self.sync_controls(window, cx);
    }
}
