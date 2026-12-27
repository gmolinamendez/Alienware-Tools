use gpui_kit::{Entity, Modifiers, Render, TestAppContext, VisualTestContext, point, px, size};

use super::*;

/// One control near the top and one in the bottom right corner of the window.
struct Controls;

fn control(selector: &'static str) -> impl IntoElement {
    div()
        .debug_selector(move || selector.into())
        .w(px(200.))
        .h(px(100.))
}

impl Render for Controls {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .justify_between()
            .child(
                div()
                    .flex()
                    .child(explain("top", "Top", "Text.", control("top")).tab_stop()),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .child(explain("corner", "Corner", "Text.", control("corner")).tab_stop()),
            )
    }
}

fn controls(cx: &mut TestAppContext) -> (Entity<Controls>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let (view, cx) = cx.add_window_view(|_, _| Controls);
    cx.simulate_resize(size(px(1024.), px(640.)));
    cx.run_until_parked();
    (view, cx)
}

fn rest_on(cx: &mut VisualTestContext, selector: &'static str) {
    let Some(bounds) = cx.debug_bounds(selector) else {
        panic!("{selector} is not drawn");
    };
    cx.simulate_mouse_move(bounds.center(), None, Modifiers::default());
    cx.run_until_parked();
}

/// Tabs forward `stops` times, as a keyboard user would.
fn tab(cx: &mut VisualTestContext, stops: usize) {
    for _ in 0..stops {
        cx.simulate_keystrokes("a");
        cx.update(|window, cx| window.focus_next(cx));
        cx.run_until_parked();
    }
}

fn wait(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(HOVER_DELAY);
    cx.run_until_parked();
}

/// The text is inside the window and clear of the control it explains.
fn assert_explains(cx: &mut VisualTestContext, selector: &'static str) {
    let (Some(text), Some(control)) = (cx.debug_bounds("explanation"), cx.debug_bounds(selector))
    else {
        panic!("no explanation of {selector}");
    };
    assert!(!text.intersects(&control), "{text:?} covers {control:?}");
    assert!(
        text.origin.x >= px(0.) && text.right() <= px(1024.),
        "{text:?}"
    );
    assert!(
        text.origin.y >= px(0.) && text.bottom() <= px(640.),
        "{text:?}"
    );
}

#[gpui_kit::test]
fn a_resting_pointer_shows_the_text_clear_of_the_control(cx: &mut TestAppContext) {
    let (_view, cx) = controls(cx);

    for selector in ["top", "corner"] {
        rest_on(cx, selector);
        assert!(cx.debug_bounds("explanation").is_none(), "shown at once");
        wait(cx);
        assert_explains(cx, selector);

        cx.simulate_mouse_move(point(px(600.), px(300.)), None, Modifiers::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("explanation").is_none());
    }
}

#[gpui_kit::test]
fn keyboard_focus_shows_the_text_and_escape_hides_it(cx: &mut TestAppContext) {
    let (_view, cx) = controls(cx);

    for selector in ["top", "corner"] {
        tab(cx, 1);
        assert_explains(cx, selector);
    }

    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(cx.debug_bounds("explanation").is_none());
}

#[test]
fn the_explanation_comes_before_the_lock_reason() {
    let text = description("Sets colours.", Some("Read-only. Enable control to apply."));
    assert_eq!(&*text, "Sets colours.\nRead-only. Enable control to apply.");
}
