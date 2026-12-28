//! What the first version says about what it cannot do yet.

use gpui_kit::prelude::*;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::Page;

fn page(cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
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
    page.update(cx, |page, cx| {
        page.custom_open = true;
        cx.notify();
    });
    cx.run_until_parked();
    // Draw again, with everything that has been read by now.
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    (page, cx)
}

#[gpui_kit::test]
fn a_curve_on_one_fan_says_what_is_missing(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);

    page.update_in(cx, |page, window, cx| {
        page.draft.set_active(0, true);
        page.after_edit(Ok(()), window, cx);
    });
    cx.run_until_parked();

    // A curve in use is saved, so nothing says otherwise.
    assert!(cx.debug_bounds("curves-not-saved").is_none());
    assert!(cx.debug_bounds("curves-missing").is_some());
}

#[gpui_kit::test]
fn what_cannot_be_changed_yet_is_not_offered(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);

    assert!(cx.debug_bounds("boost-unavailable").is_some());
    page.read_with(cx, |page, _| {
        assert!(!page.shows_overclocking);
        // The card is what builds its controls, and it was never drawn.
        assert!(page.overclocking.limit.is_none());
    });
}
