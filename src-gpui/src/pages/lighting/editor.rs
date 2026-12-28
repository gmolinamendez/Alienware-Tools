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
use crate::components::locked::locked_control;
use crate::theme::size::*;

pub(super) const NO_WRITES: &str = "Changing the lights is not available yet.";

impl Page {
    pub(super) fn strip(
        &mut self,
        layout: Layout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let apply =
            locked_control("apply-zone", "Apply to zone", NO_WRITES, window, cx).into_any_element();
        let draft = self.zone_draft();
        let refusal = draft.as_ref().and_then(|draft| {
            let inventory = self.lights.inventory.as_ref()?;
            zone_refusal(inventory, draft)
        });
        let body = draft.map(|chain| self.zone_editor(&chain, window, cx).into_any_element());
        let reveal = &self.reveals.strip;
        let header = reveal.block("reveal-apply", window, cx);
        let refusal = refusal.map(|reason| note(reason, cx));
        let locked = note(NO_WRITES, cx);
        let theme = cx.theme();
        div()
            .id("editor-strip")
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
            // Below the button, which shows its own reason beside it when
            // focused: beside it, these lines would be squeezed to nothing.
            .children(refusal)
            .child(locked)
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
                    .child(ColorPicker::new(&self.controls.colour).label("Colour"))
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
        let controls = &self.controls;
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
                    .child(
                        div().w(sizes::ACTION_MENU_WIDTH).child(
                            Select::new(&controls.action)
                                .large()
                                .accessibility_label("Step to edit"),
                        ),
                    )
                    .child(add)
                    .child(remove),
            )
            .child(
                effect.w(sizes::SELECT_WIDTH).child(
                    Select::new(&controls.effect)
                        .large()
                        .accessibility_label("Effect"),
                ),
            )
            .when(chain.is_timed(), |editor| {
                editor.child(
                    timing
                        .flex()
                        .gap(SPACE_4)
                        .child(div().flex_1().min_w_0().child(controls.speed.clone()))
                        .child(div().flex_1().min_w_0().child(controls.length.clone())),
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
