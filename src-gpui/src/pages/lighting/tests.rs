use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::*;

fn page(cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init(cx);
    });
    let (page, cx) = cx.add_window_view(Page::new);
    cx.run_until_parked();
    (page, cx)
}

#[gpui_kit::test]
fn the_first_zone_is_selected_and_drawn(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);

    page.update(cx, |page, _| {
        assert_eq!(page.lights.status, Status::Ready);
        assert_eq!(page.zone, Some(1));
    });
}

#[gpui_kit::test]
fn edits_stay_with_their_action(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);

    page.update_in(cx, |page, window, cx| {
        page.edit_zone(cx, |draft| draft.chain.edit(|action| action.speed.0 = 7));
        page.edit_zone(cx, |draft| {
            draft.chain.add();
            draft.chain.edit(|action| action.speed.0 = 9);
        });
        page.edit_zone(cx, |draft| draft.chain.select(0));
        page.sync_controls(window, cx);
    });
    cx.run_until_parked();

    page.update(cx, |page, cx| {
        assert_eq!(page.controls.speed.read(cx).value(), 7);
        assert_eq!(page.zone_draft().map(|draft| draft.chain.len()), Some(2));
    });
}
