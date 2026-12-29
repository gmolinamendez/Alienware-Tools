use std::sync::Arc;

use alien_backend::{MockBackend, ReadBackend as _};
use gpui_kit::component::Root;
use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext};

use super::*;
use crate::service::{self, LightPhase, Request};

/// The page in a window that can hold a dialog, over lights that can be written.
fn page(mock: MockBackend, cx: &mut TestAppContext) -> (Arc<MockBackend>, &mut VisualTestContext) {
    let backend = Arc::new(mock);
    let shared = backend.clone();
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init_with_writer(shared.clone(), cx);
        crate::backend::set_light_writer(shared, cx);
        service::init(None, cx);
        service::single_copy_held(cx);
    });
    let mut page: Option<Entity<Page>> = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| Page::new(window, cx));
        page = Some(view.clone());
        Root::new(view, window, cx)
    });
    cx.run_until_parked();
    (backend, cx)
}

fn click(element: &'static str, cx: &mut VisualTestContext) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let Some(bounds) = cx.debug_bounds(element) else {
        panic!("no {element}");
    };
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.run_until_parked();
}

fn phase(cx: &mut VisualTestContext) -> LightPhase {
    cx.update(|_, cx| service::state(cx).read(cx).light_phase())
}

fn dialog_open(cx: &mut VisualTestContext) -> bool {
    cx.update(gpui_kit::component::WindowExt::has_active_dialog)
}

/// Presses the dialog's button with the keyboard: from Cancel, one Tab on.
fn answer_yes(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("tab");
    cx.simulate_keystrokes("enter");
    if let Ok(keystroke) = gpui_kit::Keystroke::parse("enter") {
        cx.simulate_event(gpui_kit::KeyUpEvent { keystroke });
    }
    cx.run_until_parked();
}

#[gpui_kit::test]
fn nothing_is_asked_of_the_lights_before_yes(cx: &mut TestAppContext) {
    let (backend, cx) = page(MockBackend::default(), cx);

    click("change-lights-press", cx);

    assert!(dialog_open(cx));
    assert_eq!(phase(cx), LightPhase::Off);
    assert!(backend.light_writes().is_empty());

    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!dialog_open(cx));
    assert_eq!(phase(cx), LightPhase::Off);
    assert!(backend.light_writes().is_empty());
}

#[gpui_kit::test]
fn one_question_covers_the_later_presses_and_the_result_shows(cx: &mut TestAppContext) {
    let (backend, cx) = page(MockBackend::default(), cx);

    click("change-lights-press", cx);
    answer_yes(cx);
    assert_eq!(phase(cx), LightPhase::On);
    assert_eq!(backend.light_writes().len(), 1);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(cx.debug_bounds("light-result").is_some());

    click("change-lights-press", cx);
    assert!(!dialog_open(cx));
    assert_eq!(backend.light_writes().len(), 2);

    cx.update(|_, cx| service::send(Request::DisableLightWrites, cx));
    cx.run_until_parked();
    click("change-lights-press", cx);
    assert!(dialog_open(cx));
    assert_eq!(backend.light_writes().len(), 2);
}

#[gpui_kit::test]
fn lights_that_cannot_be_changed_show_no_controls(cx: &mut TestAppContext) {
    let Ok(mut inventory) = MockBackend::default().lighting_inventory() else {
        panic!("no mock lights");
    };
    for device in &mut inventory.devices {
        device.lights.clear();
    }
    let (_, cx) = page(MockBackend::with_lights(inventory), cx);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();

    assert!(cx.debug_bounds("change-lights").is_some());
    assert!(cx.debug_bounds("change-lights-press").is_none());
}

#[gpui_kit::test]
fn the_chosen_colour_is_ticked(cx: &mut TestAppContext) {
    let (_, cx) = page(MockBackend::default(), cx);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(cx.debug_bounds("colour-chosen-0").is_some());

    click("colour-1", cx);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();

    assert!(cx.debug_bounds("colour-chosen-1").is_some());
    assert!(cx.debug_bounds("colour-chosen-0").is_none());
}

#[gpui_kit::test]
fn the_card_stands_above_the_lights_and_no_zones_show(cx: &mut TestAppContext) {
    let (_, cx) = page(MockBackend::default(), cx);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();

    let card = cx.debug_bounds("change-lights");
    let lights = cx.debug_bounds("light-grid");
    let (Some(card), Some(lights)) = (card, lights) else {
        panic!("card {card:?}, lights {lights:?}");
    };
    assert!(card.bottom() <= lights.top());
    assert!(cx.debug_bounds("zones").is_none());
}

#[gpui_kit::test]
fn lights_that_changed_after_the_question_are_asked_about_again(cx: &mut TestAppContext) {
    let (backend, cx) = page(MockBackend::default(), cx);
    click("change-lights-press", cx);
    let Ok(mut inventory) = backend.lighting_inventory() else {
        panic!("no mock lights");
    };
    // One light more than the question was about.
    let device = &mut inventory.devices[0];
    let Some(mut light) = device.lights.first().cloned() else {
        panic!("no mock light");
    };
    light.id = 99;
    device.lights.push(light);
    backend.replace_lights(inventory);

    answer_yes(cx);

    assert!(backend.light_writes().is_empty());
    assert_eq!(phase(cx), LightPhase::Off);
    assert!(!dialog_open(cx));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(cx.debug_bounds("light-result").is_some());

    click("change-lights-press", cx);
    assert!(dialog_open(cx));
    assert!(backend.light_writes().is_empty());
}

/// The second question opens from inside the first one's Yes, and the dialog
/// that closes must not take it along.
#[gpui_kit::test]
fn lights_read_anew_while_the_question_is_open_bring_it_up_again(cx: &mut TestAppContext) {
    let (backend, cx) = page(MockBackend::default(), cx);
    click("change-lights-press", cx);
    let Ok(mut inventory) = backend.lighting_inventory() else {
        panic!("no mock lights");
    };
    inventory.names_unchecked = !inventory.names_unchecked;
    backend.replace_lights(inventory);
    cx.update(|_, cx| service::send(Request::ReadLighting, cx));
    cx.run_until_parked();

    answer_yes(cx);

    assert!(dialog_open(cx));
    assert_eq!(phase(cx), LightPhase::Off);
    assert!(backend.light_writes().is_empty());

    answer_yes(cx);

    assert_eq!(phase(cx), LightPhase::On);
    assert_eq!(backend.light_writes().len(), 1);
}
