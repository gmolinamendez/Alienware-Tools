//! The strip under the grid: the actions of the selected zone's chain.

use gpui_kit::component::button::Button;
use gpui_kit::component::color_picker::ColorPicker;
use gpui_kit::component::select::Select;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Window, div};

use super::canvas::{heading, note};
use super::draft::ChainDraft;
use super::{Layout, Page, sizes};
use crate::components::button::secondary_button;
use crate::components::locked::locked_control;
use crate::theme::size::*;

pub(super) const NO_WRITES: &str = "Read-only. Lighting writes are not available yet.";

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
        let body = draft.map(|draft| {
            self.chain_editor(&draft.chain, window, cx)
                .into_any_element()
        });
        let reveal = &self.reveals.strip;
        let header = reveal.block("reveal-effect", window, cx);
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
                    .justify_between()
                    .child(heading("Hardware effect"))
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
        let chips: Vec<_> = (0..chain.len())
            .map(|index| {
                secondary_button(("action", index), (index + 1).to_string(), cx)
                    .accessibility_label(chain.action_label(index))
                    .selected(index == chain.selected_index())
                    .on_click(cx.listener(move |page, _, window, cx| {
                        page.change_chain(window, cx, |chain| chain.select(index));
                    }))
            })
            .collect();
        let add: Button = secondary_button("action-add", "Add", cx)
            .disabled(!chain.can_add())
            .on_click(cx.listener(|page, _, window, cx| {
                page.change_chain(window, cx, ChainDraft::add);
            }));
        let remove: Button = secondary_button("action-remove", "Remove", cx)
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
                    .flex_wrap()
                    .gap(SPACE_1)
                    .children(chips)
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
                    .child(ColorPicker::new(&controls.colour).label("Colour"))
                    .child(
                        Switch::new("follow-accent")
                            .label("Follow Windows accent (not available yet)")
                            .disabled(true),
                    ),
            )
            .child(
                timing
                    .flex()
                    .gap(SPACE_4)
                    .child(div().flex_1().min_w_0().child(controls.speed.clone()))
                    .child(div().flex_1().min_w_0().child(controls.length.clone())),
            )
    }

    fn change_chain(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut ChainDraft),
    ) {
        self.edit_zone(cx, |draft| change(&mut draft.chain));
        self.sync_controls(window, cx);
    }
}
