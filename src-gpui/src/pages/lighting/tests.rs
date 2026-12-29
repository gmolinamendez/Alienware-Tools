use alien_core::{DetectedZone, Effect, EffectSpeed};
use gpui_kit::component::IndexPath;
use gpui_kit::component::select::{SelectEvent, SelectState};
use gpui_kit::{App, Entity, Modifiers, SharedString, TestAppContext, VisualTestContext};

use super::*;

fn page(cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init(cx);
        crate::service::init(None, cx);
    });
    let (page, cx) = cx.add_window_view(Page::new);
    // Most tests are of the editor, which is hidden until lights can be written.
    page.update(cx, |page, cx| {
        page.can_write = true;
        cx.notify();
    });
    cx.run_until_parked();
    (page, cx)
}

#[gpui_kit::test]
fn the_editor_is_hidden_while_lights_cannot_be_written(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    assert!(cx.debug_bounds("editor-strip").is_some());

    page.update(cx, |page, cx| {
        page.can_write = CAN_WRITE_LIGHTS;
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();

    assert!(cx.debug_bounds("editor-strip").is_none());
    assert!(cx.debug_bounds("inspector").is_none());
    assert!(cx.debug_bounds("power-light").is_some());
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
fn the_effect_steps_stay_closed_until_asked_for(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    assert!(cx.debug_bounds("effects").is_none());

    let toggle = cx
        .debug_bounds("effects-toggle")
        .map(|bounds| bounds.center());
    assert!(toggle.is_some(), "no Effects button");
    if let Some(toggle) = toggle {
        cx.simulate_click(toggle, Modifiers::none());
        cx.run_until_parked();
    }

    assert!(cx.debug_bounds("effects").is_some());
    page.update(cx, |page, _| assert!(page.effects_open));
}

#[gpui_kit::test]
fn closing_effects_goes_back_to_the_first_step(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    page.update_in(cx, |page, window, cx| {
        page.effects_open = true;
        page.change_chain(window, cx, ChainDraft::add);
    });
    cx.run_until_parked();

    let toggle = cx.debug_bounds("effects-toggle").map(|b| b.center());
    assert!(toggle.is_some(), "no Effects button");
    if let Some(toggle) = toggle {
        cx.simulate_click(toggle, Modifiers::none());
        cx.run_until_parked();
    }

    page.update(cx, |page, cx| {
        assert!(!page.effects_open);
        let draft = page.zone_draft();
        assert_eq!(draft.map(|chain| chain.selected_index()), Some(0));
        assert_eq!(selected_row(&page.controls.action, cx), Some(0));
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
fn each_step_keeps_its_effect_and_the_menu_follows(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);

    page.update_in(cx, |page, window, cx| {
        page.edit_zone(cx, |chain| {
            chain.add();
            chain.edit(|action| action.effect = Effect::Pulse);
            chain.set_speed(EffectSpeed(9));
            chain.select(0);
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
fn choosing_in_the_step_menu_edits_that_step(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    let menu = page.update_in(cx, |page, window, cx| {
        page.edit_zone(cx, |chain| {
            chain.add();
            chain.edit(|action| action.effect = Effect::Pulse);
            chain.select(0);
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
        assert_eq!(draft.map(|chain| chain.selected_index()), Some(1));
        assert_eq!(selected_row(&page.controls.effect, cx), Some(1));
    });
}

fn selected_row(state: &Entity<SelectState<Vec<SharedString>>>, cx: &App) -> Option<usize> {
    state.read(cx).selected_index(cx).map(|index| index.row)
}

#[gpui_kit::test]
fn the_power_button_light_says_where_its_colours_are_set(cx: &mut TestAppContext) {
    let (_page, cx) = page(cx);
    let light = cx.debug_bounds("power-light").map(|bounds| bounds.center());
    assert!(light.is_some(), "no power button light");
    assert!(cx.debug_bounds("explanation").is_none());

    if let Some(light) = light {
        cx.simulate_mouse_move(light, None, Modifiers::none());
        cx.run_until_parked();
        cx.executor()
            .advance_clock(crate::components::explain::HOVER_DELAY);
        cx.run_until_parked();
    }

    assert!(cx.debug_bounds("explanation").is_some());
}

#[gpui_kit::test]
fn tab_keeps_each_zone_row_in_view_when_the_page_is_stacked(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    cx.simulate_resize(gpui_kit::size(gpui_kit::px(800.), gpui_kit::px(480.)));
    page.update_in(cx, |page, window, cx| {
        window.activate_window();
        let zone = |id| DetectedZone {
            id,
            name: format!("Zone {id}"),
            light_count: 1,
        };
        if let Some(inventory) = page.lights.inventory.as_mut() {
            inventory.zones = (1..=30).map(zone).collect();
        }
        cx.notify();
    });
    cx.run_until_parked();
    // A key press makes the focus changes keyboard ones.
    cx.simulate_keystrokes("a");

    let mut seen = 0;
    for step in 0..40 {
        page.update(cx, |page, _| page.reveals.stack.focused_block.set(None));
        cx.update(|window, cx| window.focus_next(cx));
        cx.run_until_parked();
        // Draw again, at the position the page scrolled to.
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();

        let (block, view) = page.update(cx, |page, _| {
            let reveal = &page.reveals.stack;
            (reveal.focused_block.get(), reveal.scroll.bounds())
        });
        // Not every stop on this page sits in a block that scrolls it.
        let Some(block) = block else {
            continue;
        };
        seen += 1;
        assert!(
            block.top() >= view.top() - gpui_kit::px(1.)
                && block.bottom() <= view.bottom() + gpui_kit::px(1.),
            "step {step}: {block:?} is outside {view:?}"
        );
    }
    assert!(seen >= 30, "only {seen} stops were in a block");
}

#[gpui_kit::test]
fn every_control_reached_by_keyboard_explains_itself(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    // Everything on screen: the steps, and speed and length of a timed effect.
    page.update_in(cx, |page, window, cx| {
        window.activate_window();
        page.effects_open = true;
        page.change_chain(window, cx, |chain| {
            chain.edit(|action| action.effect = Effect::Pulse);
            chain.add();
        });
    });
    cx.run_until_parked();
    // A key press makes the focus changes keyboard ones.
    cx.simulate_keystrokes("a");

    // More steps than there are controls, so that every one is visited.
    for step in 0..40 {
        cx.update(|window, cx| window.focus_next(cx));
        cx.run_until_parked();
        // Draw again, at the position the page scrolled to.
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();

        assert!(
            cx.debug_bounds("explanation").is_some(),
            "step {step} has no explanation"
        );
    }
}
