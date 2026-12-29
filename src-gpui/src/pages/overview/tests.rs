use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use alien_backend::{BackendError, MockBackend, MockScenario, ReadBackend};
use alien_core::{Capabilities, LightingInventory, ThermalSnapshot};
use gpui_kit::{
    Entity, KeyUpEvent, Keystroke, Pixels, TestAppContext, VisualTestContext, px, size,
};

use super::*;

/// Past the tiles and the power mode.
const TAB_STOPS_TO_THE_HISTORY: usize = 14;

fn page(scenario: MockScenario, cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init_with(Arc::new(MockBackend::new(scenario)), cx);
        service::init(None, cx);
    });
    let (page, cx) = cx.add_window_view(Page::new);
    cx.run_until_parked();
    (page, cx)
}

fn samples(page: &Page) -> usize {
    page.history.slots[0].series.samples().count()
}

#[gpui_kit::test]
fn the_service_readings_fill_the_page(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);

    page.read_with(cx, |page, _| {
        assert!(matches!(page.thermal, Some(Ok(_))));
        assert!(matches!(page.lighting, Some(Ok(_))));
        assert_eq!(page.age, None);
    });
}

#[gpui_kit::test]
fn only_a_new_reading_adds_a_sample(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);
    let before = page.read_with(cx, |page, _| samples(page));

    // A read of the lights notifies the page, but is no new reading.
    cx.update(|_, cx| service::send(Request::ReadLighting, cx));
    cx.run_until_parked();
    page.read_with(cx, |page, _| assert_eq!(samples(page), before));

    cx.update(|_, cx| service::send(Request::Refresh, cx));
    cx.run_until_parked();
    page.read_with(cx, |page, _| assert_eq!(samples(page), before + 1));
}

#[gpui_kit::test]
fn an_old_reading_shows_its_age(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);

    cx.update(|_, cx| {
        let mut settings = service::state(cx)
            .read(cx)
            .config()
            .config()
            .settings
            .clone();
        settings.monitoring.enabled = false;
        service::send(Request::ChangeSettings(Box::new(settings)), cx);
    });
    cx.run_until_parked();

    page.read_with(cx, |page, _| {
        assert!(page.age.is_some());
        assert!(matches!(page.thermal, Some(Ok(_))));
    });
}

#[gpui_kit::test]
fn tabbing_to_a_control_below_the_fold_scrolls_it_into_view(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);
    cx.simulate_resize(size(px(1024.), px(528.)));
    cx.run_until_parked();

    for _ in 0..TAB_STOPS_TO_THE_HISTORY {
        // A key press makes the next focus change a keyboard one.
        cx.simulate_keystrokes("a");
        cx.update(|window, cx| window.focus_next(cx));
        cx.run_until_parked();
    }

    page.read_with(cx, |page, _| {
        assert!(page.reveal.scroll.offset().y < px(0.));
    });
}

/// The page's share of a 1920x1080 window: maximised above a taskbar, and
/// on the whole screen. Title, tabs and status bar take the rest.
const WIDE_PAGE_HEIGHTS: [f32; 2] = [920., 968.];

#[gpui_kit::test]
fn the_closed_page_fits_a_full_screen_window(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::FourFans, cx);
    for height in WIDE_PAGE_HEIGHTS {
        cx.simulate_resize(size(px(1920.), px(height)));
        cx.run_until_parked();

        page.read_with(cx, |page, _| {
            assert!(!page.sensors_open);
            assert_eq!(page.reveal.scroll.max_offset().y, px(0.), "at {height}");
        });
    }
    assert!(cx.debug_bounds("sensor-list").is_none());
}

/// The height of each of the five power cards.
fn card_heights(cx: &mut VisualTestContext) -> Vec<Pixels> {
    [
        "choice-card-0",
        "choice-card-1",
        "choice-card-2",
        "choice-card-3",
        "choice-card-4",
    ]
    .into_iter()
    .filter_map(|card| cx.debug_bounds(card))
    .map(|bounds| bounds.size.height)
    .collect()
}

#[gpui_kit::test]
fn the_power_cards_are_low_and_equal(cx: &mut TestAppContext) {
    let (_, cx) = page(MockScenario::FourFans, cx);
    // Wide enough for each sentence in the test font.
    cx.simulate_resize(size(px(1920.), px(968.)));
    cx.run_until_parked();
    let plain = card_heights(cx);
    assert_eq!(plain.len(), 5);
    assert!(
        plain
            .iter()
            .all(|&h| h == plain[0] && h >= px(44.) && h <= px(96.)),
        "{plain:?}"
    );
}

#[gpui_kit::test]
fn the_keyboard_opens_and_closes_the_sensor_list(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::FourFans, cx);
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    // A key press makes the focus changes keyboard ones.
    cx.simulate_keystrokes("a");
    for _ in 0..STEPS {
        page.update(cx, |page, _| page.reveal.focused_block.set(None));
        cx.update(|window, cx| window.focus_next(cx));
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let section = cx.debug_bounds("sensor-section");
        if page.read_with(cx, |page, _| page.reveal.focused_block.get()) == section {
            break;
        }
    }

    for open in [true, false] {
        cx.simulate_keystrokes("enter");
        // A button acts when the key is let go.
        if let Ok(keystroke) = Keystroke::parse("enter") {
            cx.simulate_event(KeyUpEvent { keystroke });
        }
        cx.run_until_parked();
        page.read_with(cx, |page, _| assert_eq!(page.sensors_open, open));
        assert_eq!(cx.debug_bounds("sensor-list").is_some(), open);
    }
}

/// The mock, until told that the hardware tool is gone.
struct Failing {
    mock: MockBackend,
    gone: AtomicBool,
}

impl ReadBackend for Failing {
    fn capabilities(&self) -> Result<Capabilities, BackendError> {
        self.mock.capabilities()
    }

    fn thermal_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        if self.gone.load(Ordering::SeqCst) {
            return Err(BackendError::Unavailable);
        }
        self.mock.thermal_snapshot()
    }

    fn lighting_inventory(&self) -> Result<LightingInventory, BackendError> {
        self.mock.lighting_inventory()
    }
}

#[gpui_kit::test]
fn a_failed_read_keeps_the_values_and_says_why_they_are_old(cx: &mut TestAppContext) {
    let backend = Arc::new(Failing {
        mock: MockBackend::new(MockScenario::Normal),
        gone: AtomicBool::new(false),
    });
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init_with(backend.clone(), cx);
        service::init(None, cx);
    });
    let (page, cx) = cx.add_window_view(Page::new);
    cx.run_until_parked();

    backend.gone.store(true, Ordering::SeqCst);
    cx.update(|_, cx| service::send(Request::Refresh, cx));
    cx.run_until_parked();

    page.read_with(cx, |page, _| {
        let series = &page.history.slots[0].series;
        assert_eq!(series.samples().last(), Some(None));
        assert_eq!(series.known().len(), 1);
        assert_eq!(page.problem, Some(Problem::Unavailable));
        assert!(page.age.is_some());
        assert!(matches!(page.thermal, Some(Ok(_))));
    });
}

#[gpui_kit::test]
fn the_services_banner_leaves_no_room_for_the_pages(cx: &mut TestAppContext) {
    let folder = std::env::temp_dir().join(format!("alien-one-banner-{}", std::process::id()));
    assert!(std::fs::create_dir_all(&folder).is_ok());
    assert!(std::fs::write(folder.join("settings.json"), "not settings").is_ok());
    let backend = Arc::new(Failing {
        mock: MockBackend::new(MockScenario::Normal),
        gone: AtomicBool::new(true),
    });
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init_with(backend, cx);
        service::init(Some(alien_store::Store::new(folder.clone())), cx);
    });
    let (page, cx) = cx.add_window_view(Page::new);
    cx.run_until_parked();

    let own = page.update(cx, |page, cx| {
        assert_eq!(page.problem, Some(Problem::Unavailable));
        assert!(service::has_banner(cx));
        page.problem_banner(cx).is_some()
    });

    let removed = std::fs::remove_dir_all(folder);
    assert!(!own, "two banners would show");
    assert!(removed.is_ok());
}

#[test]
fn running_curves_add_no_more_than_a_sample_per_interval() {
    let interval = Duration::from_secs(5);
    let due = |seconds, running| {
        let since = Some(Duration::from_secs(seconds));
        sample_due(since, interval, running)
    };

    assert!(sample_due(None, interval, true));
    assert!(!due(1, true));
    assert!(due(5, true));
    assert!(due(1, false));
}

/// More steps than there are controls, so that every one is visited.
const STEPS: usize = 90;

#[gpui_kit::test]
fn tab_keeps_the_focused_control_in_view_with_four_fans(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::FourFans, cx);
    // The page's share of a 640 px window, under the bars and one banner.
    cx.simulate_resize(size(px(1024.), px(480.)));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    // A key press makes the focus changes keyboard ones.
    cx.simulate_keystrokes("a");

    let mut outside = Vec::new();
    for backwards in [false, true] {
        for step in 0..STEPS {
            // A reading turns old by the wall clock, and this run takes longer
            // than that. Read again, as the running app does, so that the page
            // does not change under the test.
            cx.update(|_, cx| service::send(Request::Refresh, cx));
            cx.run_until_parked();
            page.update(cx, |page, _| page.reveal.focused_block.set(None));
            cx.update(|window, cx| {
                if backwards {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
            });
            cx.run_until_parked();
            // Draw again, at the position the page scrolled to.
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();

            let (block, view) = page.update(cx, |page, _| {
                let reveal = &page.reveal;
                (reveal.focused_block.get(), reveal.scroll.bounds())
            });
            let shown = block.is_some_and(|block| {
                block.top() >= view.top() - px(1.) && block.bottom() <= view.bottom() + px(1.)
            });
            if !shown {
                outside.push((backwards, step, block, view));
            }
        }
    }
    assert!(outside.is_empty(), "{} stops: {outside:#?}", outside.len());
}
