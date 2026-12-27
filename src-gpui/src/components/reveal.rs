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
    /// Where the block that holds the focus was last drawn.
    #[cfg(test)]
    pub focused_block: Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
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
        if !group.contains_focused(window, cx) {
            return;
        }
        #[cfg(test)]
        self.focused_block.set(Some(bounds));
        // Only when focus moves, so that the wheel can still scroll away.
        if self.shown.borrow().as_ref() == Some(&focused) {
            return;
        }
        self.shown.replace(Some(focused));
        // A pressed control is already under the pointer and must not move.
        if !window.last_input_was_keyboard() {
            return;
        }
        let up = scroll_up(bounds, self.scroll.bounds());
        if up != px(0.) {
            let offset = self.scroll.offset();
            self.scroll.set_offset(point(offset.x, offset.y - up));
            window.request_animation_frame();
        }
    }
}

/// How far the content moves up to show `block`. A block taller than the view is
/// lined up with its top, and no block has its top pushed out of `view`.
fn scroll_up(block: Bounds<Pixels>, view: Bounds<Pixels>) -> Pixels {
    let below = block.bottom() - view.bottom();
    let above = view.top() - block.top();
    if block.size.height > view.size.height {
        -above
    } else if below > px(0.) {
        below.min(-above).max(px(0.))
    } else {
        -above.max(px(0.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{bounds, size};

    fn moved(top: f32, height: f32) -> Pixels {
        let area =
            |top: f32, height: f32| bounds(point(px(0.), px(top)), size(px(100.), px(height)));
        scroll_up(area(top, height), area(100., 400.))
    }

    #[test]
    fn the_top_of_a_block_stays_in_sight() {
        // Below the view, above it, and inside it.
        assert_eq!(moved(480., 50.), px(30.));
        assert_eq!(moved(60., 50.), px(-40.));
        assert_eq!(moved(200., 50.), px(0.));
        // Taller than the view: up to its top, not to its bottom.
        assert_eq!(moved(300., 900.), px(200.));
        assert_eq!(moved(0., 900.), px(-100.));
        // Entered from below with Shift+Tab: its bottom shows, its top does not.
        assert_eq!(moved(-500., 900.), px(-600.));
    }
}
