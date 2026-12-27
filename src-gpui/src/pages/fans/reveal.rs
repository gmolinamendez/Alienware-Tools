//! Keeps the focused control on screen. GPUI does not scroll to focus.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{App, Bounds, Div, ElementId, FocusHandle, Pixels, ScrollHandle, Window};
use gpui_kit::{canvas, div, point, px};

/// The page's scroll position and the control it last moved to.
#[derive(Clone, Default)]
pub struct Reveal {
    pub scroll: ScrollHandle,
    shown: Rc<RefCell<Option<FocusHandle>>>,
}

impl Reveal {
    /// A block that is scrolled into view when focus moves to a control in it.
    pub fn block(&self, id: impl Into<ElementId>, window: &mut Window, cx: &mut App) -> Div {
        let group = window
            .use_keyed_state(id.into(), cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        let reveal = self.clone();
        let watched = group.clone();
        let watch = canvas(
            move |bounds, window, cx| reveal.follow(&watched, bounds, window, cx),
            |_, (), _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        div().relative().track_focus(&group).child(watch)
    }

    fn follow(&self, group: &FocusHandle, bounds: Bounds<Pixels>, window: &mut Window, cx: &App) {
        let Some(focused) = window.focused(cx) else {
            return;
        };
        // Only when focus moves, so that the wheel can still scroll away.
        if !group.contains_focused(window, cx) || self.shown.borrow().as_ref() == Some(&focused) {
            return;
        }
        self.shown.replace(Some(focused));
        // A pressed control is already under the pointer and must not move.
        if !window.last_input_was_keyboard() {
            return;
        }
        let view = self.scroll.bounds();
        let below = (bounds.bottom() - view.bottom()).max(px(0.));
        let above = (view.top() - bounds.top()).max(px(0.));
        if below > px(0.) || above > px(0.) {
            let offset = self.scroll.offset();
            self.scroll
                .set_offset(point(offset.x, offset.y - below + above));
            window.request_animation_frame();
        }
    }
}
