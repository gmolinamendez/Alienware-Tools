//! What holds between two panels, and between a panel and its page.

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use alien_backend::MockBackend;
use gpui_kit::component::{Root, WindowExt as _};
use gpui_kit::prelude::*;
use gpui_kit::{Entity, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext};

use super::view::present_mode;
use super::{ChoicePanel, Custom, apply_now, choice_in_force};
use crate::components::power_mode::{Ratings, Scores};
use crate::components::simple_choices::SimpleChoice;
use crate::service::{self, Control, Phase, Request};

/// A measured model, so that all four cards work from the first start.
fn start(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init_with_writer(Arc::new(MockBackend::like_the_m16_r1()), cx);
        service::init(None, cx);
        service::single_copy_held(cx);
    });
}

fn open(custom: Custom, cx: &mut TestAppContext) -> (Entity<ChoicePanel>, &mut VisualTestContext) {
    let mut panel = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| ChoicePanel::new(custom, cx));
        panel = Some(view.clone());
        Root::new(view, window, cx)
    });
    cx.run_until_parked();
    let Some(panel) = panel else {
        panic!("no panel");
    };
    (panel, cx)
}

fn pick(panel: &Entity<ChoicePanel>, choice: SimpleChoice, cx: &mut VisualTestContext) {
    panel.update_in(cx, |panel, window, cx| panel.pick(choice, window, cx));
    cx.run_until_parked();
}

/// A focused button clicks on key up, so each press needs both halves.
fn press(keys: &'static str, cx: &mut VisualTestContext) {
    for key in keys.split(' ') {
        cx.simulate_keystrokes(key);
        if let Ok(keystroke) = Keystroke::parse(key) {
            cx.simulate_event(KeyUpEvent { keystroke });
        }
    }
}

fn until(cx: &mut TestAppContext, done: impl Fn(&Control) -> bool) {
    let asked = Instant::now();
    loop {
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        if cx.update(|cx| done(service::state(cx).read(cx).control())) {
            return;
        }
        assert!(
            asked.elapsed() < Duration::from_secs(20),
            "it did not happen"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

fn written(cx: &mut TestAppContext) -> (Phase, String) {
    cx.update(|cx| {
        let service = service::state(cx);
        let control = service.read(cx).control();
        (control.phase(), format!("{:?}", control.last_write()))
    })
}

#[gpui_kit::test]
fn a_press_asks_first_and_cancel_writes_nothing(cx: &mut TestAppContext) {
    start(cx);
    let (panel, cx) = open(Custom::OnFans, cx);
    let before = written(&mut cx.cx);

    pick(&panel, SimpleChoice::MaximumFans, cx);
    assert!(cx.update(|window, cx| window.has_active_dialog(cx)));
    assert_eq!(written(&mut cx.cx), before);
    // Cancel has the focus.
    press("enter", cx);
    cx.run_until_parked();

    assert_eq!(written(&mut cx.cx), before);
}

#[gpui_kit::test]
fn a_confirmed_choice_is_sent_even_if_its_panel_goes_away(cx: &mut TestAppContext) {
    start(cx);
    let (panel, cx) = open(Custom::OnFans, cx);
    pick(&panel, SimpleChoice::MaximumFans, cx);
    press("tab enter", cx);

    // Before control is on.
    drop(panel);
    cx.update(|window, _| window.remove_window());

    until(&mut cx.cx, Control::fans_at_full);
}

#[gpui_kit::test]
fn every_panel_tells_how_the_latest_press_went(cx: &mut TestAppContext) {
    start(cx);
    let (first, cx) = open(Custom::Here, cx);
    let other = cx.update(|_, cx| cx.new(|cx| ChoicePanel::new(Custom::OnFans, cx)));
    pick(&first, SimpleChoice::Balanced, cx);
    press("tab enter", cx);
    until(&mut cx.cx, |control| {
        control.phase() == Phase::On && !control.in_flight() && control.last_write().is_some()
    });

    pick(&other, SimpleChoice::MaximumFans, cx);
    press("tab enter", cx);
    until(&mut cx.cx, Control::fans_at_full);

    let said = Some(("Maximum fans applied.".to_owned(), true));
    for panel in [first, other] {
        assert_eq!(
            panel.update(cx, |panel, cx| panel.result_below_cards(cx)),
            said
        );
    }
}

#[gpui_kit::test]
fn a_choice_without_a_panel_is_sent_only_with_control_on(cx: &mut TestAppContext) {
    start(cx);
    let (panel, window) = open(Custom::OnFans, cx);
    let cx = &mut window.cx;
    let off = written(cx);
    cx.update(|cx| apply_now(SimpleChoice::MaximumFans, cx));
    cx.run_until_parked();
    assert_eq!(written(cx), off);

    cx.update(|cx| service::send(Request::EnableControl, cx));
    until(cx, |control| {
        control.phase() == Phase::On && !control.in_flight()
    });
    cx.update(|cx| apply_now(SimpleChoice::Balanced, cx));
    until(cx, |control| {
        !control.in_flight() && control.last_write().is_some()
    });
    cx.update(|cx| apply_now(SimpleChoice::MaximumFans, cx));
    until(cx, Control::fans_at_full);
    until(cx, |control| {
        !control.in_flight() && control.curves_confirmed()
    });
    assert_eq!(
        cx.update(|cx| choice_in_force(cx)),
        Some(SimpleChoice::MaximumFans)
    );
    assert_eq!(
        panel.update(cx, |panel, cx| panel.result_below_cards(cx)),
        Some(("Maximum fans applied.".to_owned(), true))
    );
}

#[gpui_kit::test]
fn full_gaming_is_asked_for_used_and_left(cx: &mut TestAppContext) {
    start(cx);
    let (panel, cx) = open(Custom::OnFans, cx);
    pick(&panel, SimpleChoice::FullGaming, cx);
    assert!(cx.update(|window, cx| window.has_active_dialog(cx)));
    press("tab enter", cx);
    let marked = |cx: &mut VisualTestContext| cx.update(|_, cx| choice_in_force(cx));
    let asked = Instant::now();
    let said = Some(("Full Gaming applied.".to_owned(), true));
    while panel.update(cx, |panel, cx| panel.result_below_cards(cx)) != said
        || marked(cx) != Some(SimpleChoice::FullGaming)
    {
        assert!(asked.elapsed() < Duration::from_secs(20), "not applied");
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        thread::sleep(Duration::from_millis(5));
    }

    let ratings = cx.update(|_, cx| present_mode(cx).map(|mode| mode.ratings));
    let g_mode = Scores::new(5, 5, 4).map(Ratings::Estimated);
    assert_eq!(ratings, g_mode);
    assert!(cx.debug_bounds("ratings").is_some());

    cx.update(|_, cx| apply_now(SimpleChoice::MaximumFans, cx));
    until(&mut cx.cx, Control::fans_at_full);
    assert_ne!(marked(cx), Some(SimpleChoice::FullGaming));
}

#[gpui_kit::test]
fn custom_elsewhere_writes_nothing_and_opens_it_on_the_fans_page(cx: &mut TestAppContext) {
    start(cx);
    let (panel, cx) = open(Custom::OnFans, cx);
    let before = written(&mut cx.cx);

    pick(&panel, SimpleChoice::Custom, cx);

    assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
    assert_eq!(written(&mut cx.cx), before);
    assert!(!panel.update(cx, |panel, _| panel.custom_open()));
    // The Fans page is built the first time it is shown, so after the press.
    let fans = cx.update(|_, cx| cx.new(|cx| ChoicePanel::new(Custom::Here, cx)));
    assert!(fans.update(cx, |panel, _| panel.custom_open()));
}

#[gpui_kit::test]
fn ratings_show_for_a_rated_mode_and_not_while_curves_run(cx: &mut TestAppContext) {
    start(cx);
    let (panel, cx) = open(Custom::OnFans, cx);
    assert!(cx.debug_bounds("ratings").is_some());

    pick(&panel, SimpleChoice::MaximumFans, cx);
    press("tab enter", cx);
    until(&mut cx.cx, Control::fans_at_full);

    assert!(cx.debug_bounds("ratings").is_none());
}

#[gpui_kit::test]
fn an_old_reading_has_no_ratings(cx: &mut TestAppContext) {
    start(cx);
    let (_panel, cx) = open(Custom::OnFans, cx);

    cx.update(|_, cx| {
        let service = service::state(cx);
        let mut settings = service.read(cx).config().config().settings.clone();
        settings.monitoring.enabled = false;
        service::send(Request::ChangeSettings(Box::new(settings)), cx);
    });
    cx.run_until_parked();
    // The page redraws it; here the test does.
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();

    assert!(cx.debug_bounds("ratings").is_none());
}
