//! Keeps the focused control on screen. GPUI does not scroll to focus.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{App, Bounds, Div, ElementId, FocusHandle, Pixels, Point, ScrollHandle, Window};
use gpui_kit::{canvas, div, px};

/// The page's scroll position and the control it keeps in view.
#[derive(Clone, Default)]
pub struct Reveal {
    pub scroll: ScrollHandle,
    shown: Rc<RefCell<Option<Shown>>>,
    /// Set for one draw by [`Self::show_at_top`].
    at_top: Rc<std::cell::Cell<bool>>,
    /// Where the block that holds the focus was last drawn.
    #[cfg(test)]
    pub focused_block: Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
}

/// The focused control as it was last drawn.
struct Shown {
    focus: FocusHandle,
    /// The block that holds it.
    block: FocusHandle,
    bounds: Bounds<Pixels>,
    offset: Point<Pixels>,
}

impl Reveal {
    /// Moves the block that next holds the focus to the top of the view, also
    /// after a press of the pointer, so that what opens below it is seen.
    pub fn show_at_top(&self) {
        self.at_top.set(true);
    }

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
        let view = self.scroll.bounds();
        let mut offset = self.scroll.offset();
        let at_top = self.at_top.replace(false);
        // Scrolls when focus moves, and when content around a control in view
        // moves it, for example a line above that goes away. A scroll by the
        // wheel is left alone.
        let wanted = match &*self.shown.borrow() {
            Some(last) if last.focus == focused => {
                // Another block around the same control has its own bounds.
                if last.block != *group {
                    return;
                }
                last.offset == offset
                    && last.bounds != bounds
                    && scroll_up(last.bounds, view) == px(0.)
            }
            _ => true,
        };
        let mut drawn = bounds;
        // A pressed control is already under the pointer and must not move.
        if at_top || (wanted && window.last_input_was_keyboard()) {
            let up = if at_top {
                bounds.top() - view.top()
            } else {
                scroll_up(bounds, view)
            };
            if up != px(0.) {
                offset.y -= up;
                drawn.origin.y -= up;
                self.scroll.set_offset(offset);
                window.request_animation_frame();
            }
        }
        self.shown.replace(Some(Shown {
            focus: focused,
            block: group.clone(),
            bounds: drawn,
            offset,
        }));
    }
}

/// How far the content moves up to show `block`. Its top is never pushed out of
/// `view`, which matters for a block taller than the view.
fn scroll_up(block: Bounds<Pixels>, view: Bounds<Pixels>) -> Pixels {
    let below = block.bottom() - view.bottom();
    let above = view.top() - block.top();
    if below > px(0.) {
        below.min(-above).max(px(0.))
    } else {
        -above.max(px(0.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{Context, TestAppContext, bounds, point, size};

    /// A scrolled column: a line that can go away above the focused control.
    struct Column {
        reveal: Reveal,
        focus: FocusHandle,
        line: bool,
    }

    impl Render for Column {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let block = self.reveal.block("control", window, cx);
            let control = div().h(px(50.)).track_focus(&self.focus);
            div()
                .id("column")
                .track_scroll(&self.reveal.scroll)
                .overflow_y_scroll()
                .h(px(200.))
                .flex()
                .flex_col()
                .child(div().h(px(300.)).flex_shrink_0())
                .children(self.line.then(|| div().h(px(30.)).flex_shrink_0()))
                .child(block.flex_shrink_0().child(control))
                .child(div().h(px(300.)).flex_shrink_0())
        }
    }

    #[gpui_kit::test]
    fn a_focused_control_stays_in_view_when_a_line_above_it_goes(cx: &mut TestAppContext) {
        let (column, cx) = cx.add_window_view(|_, cx| Column {
            reveal: Reveal::default(),
            focus: cx.focus_handle(),
            line: true,
        });
        let draw = |cx: &mut gpui_kit::VisualTestContext| {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        };
        // A key press makes the focus change a keyboard one.
        cx.simulate_keystrokes("a");
        column.update_in(cx, |column, window, cx| column.focus.focus(window, cx));
        draw(cx);
        // At the top edge of the view, as after moving backwards to it.
        column.update(cx, |column, _| {
            column.reveal.scroll.set_offset(point(px(0.), px(-330.)));
        });
        draw(cx);

        column.update(cx, |column, cx| {
            column.line = false;
            cx.notify();
        });
        draw(cx);
        draw(cx);

        let top = column.read_with(cx, |column, _| {
            let block = column.reveal.focused_block.get();
            block.map(|block| block.top() - column.reveal.scroll.bounds().top())
        });
        assert_eq!(top, Some(px(0.)));
    }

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
        assert_eq!(moved(0., 900.), px(0.));
    }
}
