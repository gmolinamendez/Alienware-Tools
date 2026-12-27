use alien_core::{Effect, EffectSpeed};
use gpui_kit::component::IndexPath;
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::{App, Entity, SharedString, TestAppContext, VisualTestContext};

use super::*;

fn page(cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init(cx);
        crate::service::init(None, cx);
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
fn each_action_keeps_its_effect_and_the_menu_follows(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);

    page.update_in(cx, |page, window, cx| {
        page.edit_zone(cx, |draft| {
            draft.chain.add();
            draft.chain.edit(|action| action.effect = Effect::Pulse);
            draft.chain.set_speed(EffectSpeed(9));
            draft.chain.select(0);
        });
        page.sync_controls(window, cx);
    });
    cx.run_until_parked();

    page.update(cx, |page, cx| {
        assert_eq!(selected_row(&page.controls.action, cx), Some(0));
        assert_eq!(selected_row(&page.controls.effect, cx), Some(0));
        assert_eq!(page.controls.speed.read(cx).value(), 9);
    });
}

#[gpui_kit::test]
fn choosing_in_the_action_menu_edits_that_action(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    let menu = page.update_in(cx, |page, window, cx| {
        page.edit_zone(cx, |draft| {
            draft.chain.add();
            draft.chain.edit(|action| action.effect = Effect::Pulse);
            draft.chain.select(0);
        });
        page.sync_controls(window, cx);
        page.controls.action.clone()
    });

    menu.update_in(cx, |state, window, cx| {
        state.set_selected_index(Some(IndexPath::new(1)), window, cx);
        cx.emit(SelectEvent::<Vec<SharedString>>::Confirm(None));
    });
    cx.run_until_parked();

    page.update(cx, |page, cx| {
        let draft = page.zone_draft();
        assert_eq!(draft.map(|draft| draft.chain.selected_index()), Some(1));
        assert_eq!(selected_row(&page.controls.effect, cx), Some(1));
    });
}

fn selected_row(state: &Entity<SelectState<Vec<SharedString>>>, cx: &App) -> Option<usize> {
    state.read(cx).selected_index(cx).map(|index| index.row)
}
