use std::sync::Arc;

use alien_backend::MockBackend;
use gpui_kit::component::Root;
use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};

use super::*;
use crate::service::{self, Request};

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

fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn click(element: &'static str, cx: &mut VisualTestContext) {
    redraw(cx);
    let Some(bounds) = cx.debug_bounds(element) else {
        panic!("no {element}");
    };
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.run_until_parked();
}

fn shown(element: &'static str, cx: &mut VisualTestContext) -> bool {
    redraw(cx);
    cx.debug_bounds(element).is_some()
}

fn dialog_open(cx: &mut VisualTestContext) -> bool {
    cx.update(gpui_kit::component::WindowExt::has_active_dialog)
}

fn answer_yes(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("tab");
    cx.simulate_keystrokes("enter");
    if let Ok(keystroke) = gpui_kit::Keystroke::parse("enter") {
        cx.simulate_event(gpui_kit::KeyUpEvent { keystroke });
    }
    cx.run_until_parked();
}

#[gpui_kit::test]
fn the_section_is_closed_and_saves_nothing_until_both_colours(cx: &mut TestAppContext) {
    let (backend, cx) = page(MockBackend::with_m16_r1_lights(), cx);
    assert!(!shown("power-save", cx));

    click("power-button-header", cx);
    assert!(
        shown("power-advice", cx),
        "API 4 says how to get one colour"
    );
    assert!(
        !shown("plugged-chosen-0", cx),
        "nothing is chosen beforehand"
    );
    click("power-save", cx);
    assert!(!dialog_open(cx));
    click("plugged-1", cx);
    click("power-save", cx);

    assert!(!dialog_open(cx));
    assert!(backend.light_writes().is_empty());
}

#[gpui_kit::test]
fn every_save_asks_also_while_change_lights_is_confirmed(cx: &mut TestAppContext) {
    let (backend, cx) = page(MockBackend::with_m16_r1_lights(), cx);
    cx.update(|_, cx| service::send(Request::EnableLightWrites, cx));
    cx.run_until_parked();
    click("power-button-header", cx);
    click("plugged-1", cx);
    click("battery-4", cx);

    for saves in 1..=2 {
        click("power-save", cx);
        assert!(dialog_open(cx));
        assert_eq!(backend.light_writes().len(), saves - 1);
        answer_yes(cx);
        assert_eq!(backend.light_writes().len(), saves);
    }
    assert!(shown("power-result", cx));
}

#[gpui_kit::test]
fn a_laptop_without_the_known_button_has_no_section(cx: &mut TestAppContext) {
    let (_, cx) = page(MockBackend::default(), cx);

    assert!(shown("change-lights", cx));
    assert!(!shown("power-button", cx));
}

#[gpui_kit::test]
fn the_open_section_at_720p_can_be_scrolled(cx: &mut TestAppContext) {
    let backend = Arc::new(MockBackend::with_m16_r1_lights());
    let shared = backend.clone();
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init_with_writer(shared.clone(), cx);
        crate::backend::set_light_writer(shared, cx);
        service::init(None, cx);
    });
    let (page, cx) = cx.add_window_view(Page::new);
    // The page in a 1280 by 720 window, without its title, tabs and status bar.
    cx.simulate_resize(size(px(1280.), px(608.)));
    redraw(cx);

    click("power-button-header", cx);
    redraw(cx);

    let below = page.update(cx, |page, _| page.reveals.main.scroll.max_offset());
    assert!(below.y > px(0.), "{below:?}");
}
