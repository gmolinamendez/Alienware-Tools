//! The strip under the grid: the actions of the selected zone's chain.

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
            zone_refusal(inventory, &draft.chain)
        });
        let body = draft.map(|draft| {
            self.chain_editor(&draft.chain, window, cx)
                .into_any_element()
        });
        let reveal = &self.reveals.strip;
        let header = reveal.block("reveal-effect", window, cx);
        let refusal = refusal.map(|reason| note(reason, cx));
        let theme = cx.theme();
        div()
            .id("editor-strip")
            .track_scroll(&reveal.scroll)
            .h(layout.strip)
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
                    .gap(SPACE_3)
                    .child(heading("Effect"))
                    .child(div().flex_1().min_w_0().children(refusal))
                    .child(apply),
            )
            .map(|strip| match body {
                Some(body) => strip.child(body),
                None => strip.child(note("Select a zone to edit its effect.", cx)),
            })
    }

    fn chain_editor(
        &self,
        chain: &ChainDraft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let add: Button = secondary_button("action-add", "Add action", cx)
            .disabled(!chain.can_add())
            .on_click(cx.listener(|page, _, window, cx| {
                page.change_chain(window, cx, ChainDraft::add);
            }));
        let remove: Button = secondary_button("action-remove", "Remove action", cx)
            .disabled(!chain.can_remove())
            .on_click(cx.listener(|page, _, window, cx| {
                page.change_chain(window, cx, ChainDraft::remove);
            }));
        let controls = &self.controls;
        let reveal = &self.reveals.strip;
        let actions = reveal.block("reveal-actions", window, cx);
        let effect = reveal.block("reveal-colour", window, cx);
        let timing = reveal.block("reveal-timing", window, cx);
        div()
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
                                .accessibility_label("Action to edit"),
                        ),
                    )
                    .child(add)
                    .child(remove),
            )
            .child(
                effect
                    .flex()
                    .items_center()
                    .gap(SPACE_3)
                    .child(
                        div().w(sizes::SELECT_WIDTH).child(
                            Select::new(&controls.effect)
                                .large()
                                .accessibility_label("Effect"),
                        ),
                    )
                    .child(ColorPicker::new(&controls.colour).label("Colour")),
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

    pub(super) fn change_chain(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut ChainDraft),
    ) {
        self.edit_zone(cx, |draft| change(&mut draft.chain));
        self.sync_controls(window, cx);
    }
}
