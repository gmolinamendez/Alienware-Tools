//! The page with cooling control on, against the mock and its real fan loop.

use std::thread;
use std::time::{Duration, Instant};

use gpui_kit::prelude::*;
use gpui_kit::{Entity, Focusable as _, TestAppContext, VisualTestContext};

use super::Page;
use crate::components::maximum_fans::flat_out;
use crate::service::{self, Control, Phase, Request};

const DEADLINE: Duration = Duration::from_secs(20);

/// Waits for what the loop, on its own thread, has yet to do. A fixed pause is
/// not enough: it takes new curves at its next step, and a busy machine is slow.
pub(super) fn until(cx: &mut TestAppContext, true_now: impl Fn(&Control) -> bool) {
    let asked = Instant::now();
    loop {
        cx.executor().advance_clock(Duration::from_millis(200));
        cx.run_until_parked();
        if cx.update(|cx| true_now(service::state(cx).read(cx).control())) {
            return;
        }
        assert!(asked.elapsed() < DEADLINE, "it did not happen");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Control on, with a normal mode to go back to.
pub(super) fn ready(cx: &mut TestAppContext) {
    cx.update(|cx| {
        service::single_copy_held(cx);
        service::send(Request::EnableControl, cx);
    });
    cx.run_until_parked();
    cx.update(|cx| service::send(Request::ApplyPowerMode { index: 2 }, cx));
    until(cx, |control| control.return_mode().is_some());
}

/// Every fan at full, once the loop holds them there.
pub(super) fn run_maximum_fans(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let service = service::state(cx);
        let snapshot = service.read(cx).telemetry().snapshot().cloned();
        let curves = snapshot
            .and_then(|read| flat_out(read.fans.len(), &read.temperatures))
            .unwrap_or_default();
        service::send(Request::ApplyCurves(curves), cx);
    });
    until(cx, Control::fans_at_full);
}

fn page(cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init(cx);
        service::init(None, cx);
    });
    let mut page = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| Page::new(window, cx));
        page = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    cx.run_until_parked();
    let Some(page) = page else {
        panic!("no page");
    };
    page.update(cx, |page, cx| page.open_custom(cx));
    cx.run_until_parked();
    (page, cx)
}

fn off_and_on(cx: &mut TestAppContext) {
    cx.update(|cx| service::send(Request::DisableControl, cx));
    until(cx, |control| {
        control.phase() == Phase::Off && !control.in_flight()
    });
    cx.update(|cx| service::send(Request::EnableControl, cx));
    until(cx, |control| control.phase() == Phase::On);
}

/// Curves and Maximum fans must not ask for a mode the app already has.
#[gpui_kit::test]
fn the_return_mode_is_still_known_after_control_goes_off_and_on(cx: &mut TestAppContext) {
    cx.update(|cx| {
        crate::backend::init(cx);
        service::init(None, cx);
    });
    ready(cx);

    off_and_on(cx);

    let known = cx.update(|cx| {
        let service = service::state(cx);
        let control = service.read(cx).control();
        (control.return_mode(), control.mode_code(2))
    });
    assert_eq!(known, (Some(161), Some(161)));
}

fn shown(page: &Entity<Page>, cx: &mut VisualTestContext) -> Option<usize> {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    page.update(cx, |page, cx| {
        page.mode_menu.as_ref().and_then(|menu| menu.picked(cx))
    })
}

/// The computer reads as manual then, which is not a mode to choose.
#[gpui_kit::test]
fn the_menu_does_not_preselect_manual_while_curves_run(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    ready(&mut cx.cx);
    assert_eq!(shown(&page, cx), Some(2));
    page.update(cx, |page, _| page.chosen_state = Some(2));

    run_maximum_fans(&mut cx.cx);

    assert_eq!(shown(&page, cx), None);
}

/// Apply goes away once its mode is in use, and must not take the focus along.
#[gpui_kit::test]
fn the_focus_returns_to_the_menu_when_apply_goes_away(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    ready(&mut cx.cx);
    page.update(cx, |page, _| page.chosen_state = Some(3));
    assert_eq!(shown(&page, cx), Some(3));
    let on_apply = |page: &Entity<Page>, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            let menu = page.read(cx).mode_menu.as_ref();
            menu.is_some_and(|menu| menu.apply_focus.contains_focused(window, cx))
        })
    };
    cx.update(|window, _| window.activate_window());
    for _ in 0..40 {
        if on_apply(&page, cx) {
            break;
        }
        cx.update(|window, cx| window.focus_next(cx));
        cx.run_until_parked();
    }
    assert!(on_apply(&page, cx), "Apply was not reached with Tab");

    cx.update(|_, cx| service::send(Request::ApplyPowerMode { index: 3 }, cx));
    until(&mut cx.cx, |control| !control.in_flight());
    cx.update(|_, cx| service::send(Request::Refresh, cx));
    cx.run_until_parked();
    shown(&page, cx);
    shown(&page, cx);

    let on_menu = cx.update(|window, cx| {
        let menu = page.read(cx).mode_menu.as_ref();
        menu.is_some_and(|menu| menu.state.focus_handle(cx).is_focused(window))
    });
    assert!(on_menu);
}
