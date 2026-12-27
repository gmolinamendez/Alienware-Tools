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
fn a_translucent_pick_is_made_opaque_in_the_picker(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    let pickers = page.update(cx, |page, _| {
        let controls = &page.controls;
        [
            &controls.colour,
            &controls.power_ac,
            &controls.power_battery,
        ]
        .map(Clone::clone)
    });

    for picker in &pickers {
        picker.update_in(cx, |picker, window, cx| {
            picker.update_color(gpui_kit::hsla(0., 1., 0.5, 0.25), window, cx);
        });
    }
    cx.run_until_parked();

    for picker in &pickers {
        picker.update(cx, |picker, _| {
            assert_eq!(picker.value().map(|colour| colour.a), Some(1.));
        });
    }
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
