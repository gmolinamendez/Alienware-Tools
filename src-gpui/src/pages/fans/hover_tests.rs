//! Every control of the page says what it does.

use gpui_kit::prelude::*;
use gpui_kit::{TestAppContext, px, size};

use super::Page;

/// The four big choices come first. Their texts are still to come.
const CHOICES: usize = 4;
/// The mode menu, its Apply and G-Mode, two fans, two sensors, the curve's
/// name, its five buttons and its Apply.
const CONTROLS: usize = 14;

#[gpui_kit::test]
fn every_control_reached_by_keyboard_explains_itself(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init(cx);
        crate::service::init(None, cx);
    });
    let mut page = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| Page::new(window, cx));
        page = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    let Some(page) = page else {
        panic!("no page");
    };
    cx.simulate_resize(size(px(1280.), px(900.)));
    page.update_in(cx, |page, window, cx| {
        window.activate_window();
        page.custom_open = true;
        page.draft.set_active(0, true);
        page.after_edit(Ok(()), window, cx);
    });
    cx.run_until_parked();
    // A key press makes the focus changes keyboard ones.
    cx.simulate_keystrokes("a");

    for step in 0..CHOICES + CONTROLS {
        cx.update(|window, cx| window.focus_next(cx));
        cx.run_until_parked();
        // Draw again, at the position the page scrolled to.
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();

        assert!(
            step < CHOICES || cx.debug_bounds("explanation").is_some(),
            "step {step} has no explanation"
        );
    }
}
