use std::sync::Arc;

use alien_backend::{BackendError, MockBackend, MockScenario};
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::Page;

fn page(scenario: MockScenario, cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
    let backend = Arc::new(MockBackend::new(scenario));
    let (page, cx) = cx.add_window_view(move |_, cx| Page::with_backend(backend, cx));
    cx.run_until_parked();
    (page, cx)
}

#[gpui_kit::test]
fn a_working_backend_gives_data(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);
    page.update(cx, |page, _| {
        assert!(page.failure.is_none());
        assert_eq!(
            page.data.as_ref().map(|data| data.snapshot.fans.len()),
            Some(2)
        );
    });
}

#[gpui_kit::test]
fn no_fan_device_leaves_no_data(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::NoFanDevice, cx);
    page.update(cx, |page, _| {
        assert!(matches!(page.failure, Some(BackendError::NoFanDevice)));
        assert!(page.data.is_none());
    });
}

#[gpui_kit::test]
fn missing_rights_are_reported(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::NotAdministrator, cx);
    page.update(cx, |page, _| {
        assert!(matches!(page.failure, Some(BackendError::NotAdministrator)));
    });
}

#[gpui_kit::test]
fn the_curve_can_be_edited_from_the_keyboard(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);
    page.update_in(cx, |page, window, cx| {
        page.draft.set_active(0, true);
        page.after_edit(Ok(()), window, cx);
        page.plot_focus.focus(window, cx);
    });
    cx.run_until_parked();

    cx.simulate_keystrokes("insert shift-up");

    page.update(cx, |page, _| {
        let boost = page
            .draft
            .curve()
            .and_then(|curve| curve.points().get(1))
            .map(|point| point.boost);
        assert_eq!(boost, Some(55));
        assert_eq!(page.columns.len(), 3);
    });
}

#[gpui_kit::test]
fn only_a_drawn_page_is_polled(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);
    page.update(cx, |page, cx| {
        page.drawn = false;
        page.poll(cx);
        assert!(page.reading.is_none());
        page.drawn = true;
        page.poll(cx);
        assert!(page.reading.is_some());
    });
}
