//! The four choices: what is marked, what one press does, and the keyboard.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use alien_backend::{BackendError, MockBackend, ReadBackend};
use alien_core::{Capabilities, LightingInventory, PowerMode, TemperatureReading, ThermalSnapshot};
use gpui_kit::component::WindowExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Context, Entity, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext, Window,
};

use super::Page;
use super::control_tests::until;
use crate::choice_panel::request_for;
use crate::components::simple_choices::SimpleChoice;
use crate::service::processes::Processes;
use crate::service::{self, Control, Phase, Request};
use alien_core::{CurveData, FanCurve, SavedCurve};

/// What these tests ask of the panel on the page.
impl Page {
    pub(super) fn pick(
        &mut self,
        choice: SimpleChoice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.choices
            .update(cx, |panel, cx| panel.pick(choice, window, cx));
    }

    pub(super) fn result_below_cards(&self, cx: &App) -> Option<(String, bool)> {
        self.choices.read(cx).result_below_cards(cx)
    }

    fn selected_choice(&self, cx: &App) -> Option<SimpleChoice> {
        self.choices.read(cx).selected_choice(cx)
    }

    fn custom_open(&self, cx: &App) -> bool {
        self.choices.read(cx).custom_open()
    }

    pub(in crate::pages) fn open_custom(&mut self, cx: &mut Context<Self>) {
        self.choices.update(cx, |panel, cx| panel.show_custom(cx));
    }
}

/// The mock with a mode another program can change, and optionally no sensor
/// that reads.
struct Other {
    mode: Arc<AtomicU8>,
    silent: bool,
}

impl ReadBackend for Other {
    fn capabilities(&self) -> Result<Capabilities, BackendError> {
        MockBackend::default().capabilities()
    }

    fn thermal_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        let mut snapshot = MockBackend::default().thermal_snapshot()?;
        let raw = self.mode.load(Ordering::Relaxed);
        snapshot.power_mode = Some(PowerMode {
            raw,
            name: String::new(),
        });
        if self.silent {
            let silent = |sensor: &TemperatureReading| TemperatureReading {
                temperature: None,
                ..sensor.clone()
            };
            snapshot.temperatures = snapshot.temperatures.iter().map(silent).collect();
        }
        Ok(snapshot)
    }

    fn lighting_inventory(&self) -> Result<LightingInventory, BackendError> {
        MockBackend::default().lighting_inventory()
    }
}

fn start(cx: &mut TestAppContext, backend: impl FnOnce(&mut App)) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        backend(cx);
        service::init(None, cx);
    });
}

fn open(cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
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
    (page, cx)
}

/// Balanced has been applied once, and control is off again.
fn learned(cx: &mut TestAppContext) {
    start(cx, crate::backend::init);
    learn(cx);
}

fn learn(cx: &mut TestAppContext) {
    cx.update(|cx| {
        service::single_copy_held(cx);
        service::send(Request::EnableControl, cx);
    });
    cx.run_until_parked();
    cx.update(|cx| service::send(Request::ApplyPowerMode { index: 1 }, cx));
    until(cx, |control| control.mode_code(1).is_some());
    cx.update(|cx| service::send(Request::DisableControl, cx));
    until(cx, |control| {
        control.phase() == Phase::Off && !control.in_flight()
    });
}

fn written(cx: &mut VisualTestContext) -> (Phase, String) {
    cx.update(|_, cx| {
        let service = service::state(cx);
        let control = service.read(cx).control();
        (control.phase(), format!("{:?}", control.last_write()))
    })
}

fn asking(cx: &mut VisualTestContext) -> bool {
    cx.run_until_parked();
    cx.update(|window, cx| window.has_active_dialog(cx))
}

/// A focused button clicks on key up, so each press needs both halves.
fn press(keys: &'static str, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    for key in keys.split(' ') {
        cx.simulate_keystrokes(key);
        if let Ok(keystroke) = Keystroke::parse(key) {
            cx.simulate_event(KeyUpEvent { keystroke });
        }
    }
    cx.run_until_parked();
}

fn pick(page: &Entity<Page>, choice: SimpleChoice, cx: &mut VisualTestContext) {
    page.update_in(cx, |page, window, cx| page.pick(choice, window, cx));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn the_mark_follows_the_computer_and_not_the_last_press(cx: &mut TestAppContext) {
    let mode = Arc::new(AtomicU8::new(163));
    let backend = Other {
        mode: mode.clone(),
        silent: false,
    };
    start(cx, |cx| crate::backend::init_with(Arc::new(backend), cx));
    let (page, cx) = open(cx);
    let marked = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| service::send(Request::Refresh, cx));
        cx.run_until_parked();
        page.update(cx, |page, cx| page.selected_choice(cx))
    };

    assert_eq!(marked(cx), Some(SimpleChoice::Quiet));
    mode.store(160, Ordering::Relaxed);
    assert_eq!(marked(cx), Some(SimpleChoice::Balanced));
    mode.store(164, Ordering::Relaxed);
    assert_eq!(marked(cx), None);
}

#[gpui_kit::test]
fn maximum_fans_is_refused_when_no_sensor_reads(cx: &mut TestAppContext) {
    let backend = Other {
        mode: Arc::new(AtomicU8::new(160)),
        silent: true,
    };
    start(cx, |cx| crate::backend::init_with(Arc::new(backend), cx));
    let (page, cx) = open(cx);

    let refused = page.update(cx, |_, cx| {
        request_for(SimpleChoice::MaximumFans, cx)?.err()
    });

    assert_eq!(
        refused.as_deref(),
        Some("No temperature sensor has a reading.")
    );
}

#[gpui_kit::test]
fn one_press_asks_once_and_cancel_writes_nothing(cx: &mut TestAppContext) {
    learned(cx);
    let (page, cx) = open(cx);
    let before = written(cx);

    pick(&page, SimpleChoice::Balanced, cx);
    assert!(asking(cx));
    // Cancel has the focus.
    press("enter", cx);

    assert!(!asking(cx), "a second confirmation");
    assert_eq!(written(cx), before);
}

#[gpui_kit::test]
fn confirming_turns_control_on_and_applies(cx: &mut TestAppContext) {
    learned(cx);
    let (page, cx) = open(cx);

    pick(&page, SimpleChoice::Balanced, cx);
    press("tab enter", cx);
    until(&mut cx.cx, |control| !control.in_flight());

    assert!(!asking(cx), "a second confirmation");
    let (phase, write) = written(cx);
    assert_eq!(phase, Phase::On);
    assert!(
        write.contains("PowerMode") && write.contains("Confirmed"),
        "{write}"
    );
}

#[gpui_kit::test]
fn no_card_turns_control_on_while_monitoring_is_off(cx: &mut TestAppContext) {
    learned(cx);
    let (page, cx) = open(cx);
    cx.update(|_, cx| {
        let service = service::state(cx);
        let mut settings = service.read(cx).config().config().settings.clone();
        settings.monitoring.enabled = false;
        service::send(Request::ChangeSettings(Box::new(settings)), cx);
    });
    cx.run_until_parked();

    pick(&page, SimpleChoice::Balanced, cx);

    assert!(!asking(cx), "a card was offered");
    assert_eq!(written(cx), (Phase::Off, "None".to_owned()));
}

#[gpui_kit::test]
fn every_card_is_reached_and_pressed_with_the_keyboard(cx: &mut TestAppContext) {
    learned(cx);
    let (page, cx) = open(cx);
    // The nth card, counted from the start of the page.
    let enter_on = |card: usize, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.blur(cx);
            (0..card).for_each(|_| window.focus_next(cx));
        });
        press("enter", cx);
    };
    let close = |cx: &mut VisualTestContext| {
        press("escape", cx);
        assert!(!asking(cx));
    };

    // Quiet is not known on the mock, so it asks nothing.
    enter_on(1, cx);
    assert!(!asking(cx));
    enter_on(2, cx);
    assert!(asking(cx), "Balanced");
    close(cx);
    enter_on(3, cx);
    assert!(asking(cx), "Full Gaming");
    close(cx);
    enter_on(4, cx);
    assert!(asking(cx), "Maximum fans");
    close(cx);
    enter_on(5, cx);
    assert!(page.update(cx, |page, cx| page.custom_open(cx)), "Custom");
}

/// The panel holds the flag, and the page draws the part it opens.
#[gpui_kit::test]
fn pressing_custom_draws_the_rest_of_the_page(cx: &mut TestAppContext) {
    start(cx, crate::backend::init);
    let (page, cx) = open(cx);
    assert!(cx.debug_bounds("custom-part").is_none());

    pick(&page, SimpleChoice::Custom, cx);
    assert!(cx.debug_bounds("custom-part").is_some());

    pick(&page, SimpleChoice::Custom, cx);
    assert!(cx.debug_bounds("custom-part").is_none());
}

fn confirm_and_wait(cx: &mut VisualTestContext, done: impl Fn(&Control) -> bool) {
    press("tab enter", cx);
    until(&mut cx.cx, done);
}

fn marked(page: &Entity<Page>, cx: &mut VisualTestContext) -> Option<SimpleChoice> {
    page.update(cx, |page, cx| page.selected_choice(cx))
}

#[gpui_kit::test]
fn maximum_fans_from_control_off_runs_and_is_marked(cx: &mut TestAppContext) {
    learned(cx);
    let (page, cx) = open(cx);

    pick(&page, SimpleChoice::MaximumFans, cx);
    confirm_and_wait(cx, Control::fans_at_full);

    assert_eq!(marked(&page, cx), Some(SimpleChoice::MaximumFans));
    let said = page.update(cx, |page, cx| page.result_below_cards(cx));
    assert_eq!(said, Some(("Maximum fans applied.".to_owned(), true)));
}

/// Curves that hold the first sensor's own shape, not full speed.
fn own_curves(cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        let service = service::state(cx);
        let snapshot = service.read(cx).telemetry().snapshot().cloned();
        let Some(snapshot) = snapshot else {
            panic!("nothing read");
        };
        let curve = |fan| SavedCurve {
            fan,
            sensor: 0,
            sensor_name: snapshot.temperatures[0].name.clone(),
            curve: CurveData::Usable(FanCurve::default()),
        };
        let curves = (0..snapshot.fans.len()).map(curve).collect();
        service::send(Request::ApplyCurves(curves), cx);
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn running_curves_are_marked_only_once_confirmed(cx: &mut TestAppContext) {
    learned(cx);
    let (page, cx) = open(cx);
    pick(&page, SimpleChoice::MaximumFans, cx);
    confirm_and_wait(cx, Control::fans_at_full);

    own_curves(cx);
    // Never the previous curves' mark while the new ones are on their way.
    assert_ne!(marked(&page, cx), Some(SimpleChoice::MaximumFans));
    until(&mut cx.cx, |control| {
        control.curves_confirmed() && !control.fans_at_full()
    });

    assert_eq!(marked(&page, cx), Some(SimpleChoice::Custom));
}

#[gpui_kit::test]
fn a_page_opened_on_running_curves_shows_custom_until_closed(cx: &mut TestAppContext) {
    learned(cx);
    let (page, cx) = open(cx);
    pick(&page, SimpleChoice::Balanced, cx);
    confirm_and_wait(cx, |control| {
        control.phase() == Phase::On && !control.in_flight()
    });
    own_curves(cx);
    until(&mut cx.cx, Control::curves_confirmed);

    let (second, cx) = open(&mut cx.cx);
    assert!(second.update(cx, |page, cx| page.custom_open(cx)));
    pick(&second, SimpleChoice::Custom, cx);
    cx.update(|_, cx| service::send(Request::Refresh, cx));
    cx.run_until_parked();

    assert!(!second.update(cx, |page, cx| page.custom_open(cx)));
}

#[gpui_kit::test]
fn a_write_that_fails_is_said_while_custom_is_closed(cx: &mut TestAppContext) {
    learned(cx);
    let (page, cx) = open(cx);
    cx.update(|_, cx| service::send(Request::EnableControl, cx));
    cx.run_until_parked();

    // One curve for two fans is refused.
    cx.update(|_, cx| service::send(Request::ApplyCurves(Vec::new()), cx));
    cx.run_until_parked();

    let said = page.update(cx, |page, cx| page.result_below_cards(cx));
    assert!(matches!(said, Some((_, false))), "{said:?}");
}

#[gpui_kit::test]
fn a_start_that_fails_later_writes_nothing_and_keeps_its_reason(cx: &mut TestAppContext) {
    // An empty list counts as one that could not be read, so name something.
    let programs = Arc::new(Mutex::new(vec!["other.exe".to_owned()]));
    let listed = programs.clone();
    let processes: Processes = Arc::new(move || {
        let listed = listed.lock().unwrap_or_else(PoisonError::into_inner);
        listed.clone()
    });
    start(cx, |cx| {
        crate::backend::init(cx);
        crate::backend::set_processes(processes, cx);
    });
    learn(cx);
    let (page, cx) = open(cx);
    *programs.lock().unwrap_or_else(PoisonError::into_inner) = vec!["alienfan-gui.exe".into()];

    pick(&page, SimpleChoice::Balanced, cx);
    confirm_and_wait(cx, |control| !control.in_flight());

    // Nothing was written, and no earlier result is left to mislead.
    assert_eq!(written(cx), (Phase::Off, "None".to_owned()));
    let line = said(&page, cx);
    assert!(
        matches!(&line, Some((text, false)) if text.starts_with("Balanced was not applied. ")),
        "{line:?}"
    );
}

fn said(page: &Entity<Page>, cx: &mut VisualTestContext) -> Option<(String, bool)> {
    page.update(cx, |page, cx| page.result_below_cards(cx))
}

#[gpui_kit::test]
fn a_new_press_never_shows_the_result_of_the_one_before(cx: &mut TestAppContext) {
    learned(cx);
    let (page, cx) = open(cx);
    pick(&page, SimpleChoice::Balanced, cx);
    confirm_and_wait(cx, |control| {
        control.phase() == Phase::On && !control.in_flight() && control.last_write().is_some()
    });
    assert_eq!(
        said(&page, cx),
        Some(("Balanced applied.".to_owned(), true))
    );

    pick(&page, SimpleChoice::MaximumFans, cx);
    press("tab enter", cx);
    let on_the_way = said(&page, cx);
    assert!(
        on_the_way
            .as_ref()
            .is_none_or(|(line, _)| line.contains("Maximum fans")),
        "{on_the_way:?}"
    );
    until(&mut cx.cx, Control::fans_at_full);

    assert_eq!(
        said(&page, cx),
        Some(("Maximum fans applied.".to_owned(), true))
    );
}

#[gpui_kit::test]
fn a_refused_press_says_that_and_why(cx: &mut TestAppContext) {
    let programs = Arc::new(Mutex::new(vec!["other.exe".to_owned()]));
    let listed = programs.clone();
    let processes: Processes = Arc::new(move || {
        let listed = listed.lock().unwrap_or_else(PoisonError::into_inner);
        listed.clone()
    });
    start(cx, |cx| {
        crate::backend::init(cx);
        crate::backend::set_processes(processes, cx);
    });
    learn(cx);
    let (page, cx) = open(cx);
    pick(&page, SimpleChoice::Balanced, cx);
    confirm_and_wait(cx, |control| {
        control.phase() == Phase::On && !control.in_flight() && control.last_write().is_some()
    });
    *programs.lock().unwrap_or_else(PoisonError::into_inner) = vec!["alienfan-gui.exe".into()];

    pick(&page, SimpleChoice::MaximumFans, cx);
    confirm_and_wait(cx, |control| {
        !control.in_flight() && control.last_write().is_some()
    });

    let line = said(&page, cx);
    assert!(
        matches!(&line, Some((text, false)) if !text.contains("Balanced")),
        "{line:?}"
    );
}

#[gpui_kit::test]
fn an_old_reading_marks_nothing(cx: &mut TestAppContext) {
    let backend = Other {
        mode: Arc::new(AtomicU8::new(160)),
        silent: false,
    };
    start(cx, |cx| crate::backend::init_with(Arc::new(backend), cx));
    let (page, cx) = open(cx);
    assert_eq!(marked(&page, cx), Some(SimpleChoice::Balanced));

    cx.update(|_, cx| {
        let service = service::state(cx);
        let mut settings = service.read(cx).config().config().settings.clone();
        settings.monitoring.enabled = false;
        service::send(Request::ChangeSettings(Box::new(settings)), cx);
    });
    cx.run_until_parked();

    assert_eq!(marked(&page, cx), None);
}

#[gpui_kit::test]
fn after_off_and_on_nothing_is_said_about_the_press_before(cx: &mut TestAppContext) {
    learned(cx);
    let (page, cx) = open(cx);
    pick(&page, SimpleChoice::MaximumFans, cx);
    confirm_and_wait(cx, Control::fans_at_full);

    cx.update(|_, cx| service::send(Request::DisableControl, cx));
    until(&mut cx.cx, |control| {
        control.phase() == Phase::Off && !control.in_flight()
    });
    assert_eq!(said(&page, cx), None);
    cx.update(|_, cx| service::send(Request::EnableControl, cx));
    until(&mut cx.cx, |control| control.phase() == Phase::On);

    assert_eq!(said(&page, cx), None);
}

#[gpui_kit::test]
fn all_four_cards_work_at_the_first_start_of_a_measured_model(cx: &mut TestAppContext) {
    start(cx, |cx| {
        crate::backend::init_with_writer(Arc::new(MockBackend::like_the_m16_r1()), cx);
    });
    cx.update(service::single_copy_held);
    let (page, cx) = open(cx);

    let refused = page.update(cx, |_, cx| {
        // Full Gaming has its own rule for when it is offered.
        SimpleChoice::ALL
            .into_iter()
            .filter(|&choice| choice != SimpleChoice::FullGaming)
            .filter_map(|choice| request_for(choice, cx)?.err())
            .collect::<Vec<_>>()
    });
    assert!(page.update(cx, |page, _| page.data.is_some()));
    assert!(refused.is_empty(), "{refused:?}");
    pick(&page, SimpleChoice::MaximumFans, cx);
    press("tab enter", cx);
    assert!(!asking(cx), "a second confirmation");
    until(&mut cx.cx, Control::fans_at_full);

    assert_eq!(marked(&page, cx), Some(SimpleChoice::MaximumFans));
}

#[gpui_kit::test]
fn unknown_modes_give_one_line_that_says_how_to_set_them_up(cx: &mut TestAppContext) {
    start(cx, crate::backend::init);
    cx.update(service::single_copy_held);

    let (_, cx) = open(cx);

    assert!(cx.debug_bounds("set-up-modes").is_some());
    assert!(cx.debug_bounds("card-note").is_none(), "no curve is saved");
}

/// The line stays, as the reason, and offers nothing that cannot work.
fn assert_only_the_reason(cx: &mut TestAppContext) {
    let (_, cx) = open(cx);

    assert!(cx.debug_bounds("modes-hint").is_some());
    assert!(cx.debug_bounds("set-up-modes").is_none());
    let why = cx.update(|_, cx| service::state(cx).read(cx).cannot_turn_on());
    assert!(why.is_some());
}

#[gpui_kit::test]
fn a_read_only_computer_is_not_asked_to_set_up_modes(cx: &mut TestAppContext) {
    start(cx, |cx| {
        crate::backend::init_with(Arc::new(MockBackend::default()), cx);
    });
    cx.update(service::single_copy_held);

    assert_only_the_reason(cx);
}

#[gpui_kit::test]
fn a_second_copy_is_not_asked_to_set_up_modes(cx: &mut TestAppContext) {
    start(cx, crate::backend::init);

    assert_only_the_reason(cx);
}

#[gpui_kit::test]
fn with_every_mode_known_there_is_nothing_to_set_up(cx: &mut TestAppContext) {
    start(cx, |cx| {
        crate::backend::init_with_writer(Arc::new(MockBackend::like_the_m16_r1()), cx);
    });
    cx.update(service::single_copy_held);

    let (_, cx) = open(cx);

    assert!(cx.debug_bounds("modes-hint").is_none());
}

fn mode_list_focused(page: &Entity<Page>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| {
        let page = page.read(cx);
        let menu = page.mode_menu.as_ref();
        menu.is_some_and(|menu| menu.focus_handle(cx).is_focused(window))
    })
}

#[gpui_kit::test]
fn setting_up_opens_custom_with_the_mode_list_focused(cx: &mut TestAppContext) {
    start(cx, crate::backend::init);
    let (page, cx) = open(cx);

    cx.update(crate::choice_panel::set_up_power_modes);
    cx.run_until_parked();

    assert!(mode_list_focused(&page, cx));
    assert!(!asking(cx), "nothing is tried by itself");
}

#[gpui_kit::test]
fn setting_up_from_another_page_works_on_a_fans_page_made_after(cx: &mut TestAppContext) {
    start(cx, crate::backend::init);
    let empty = cx.add_empty_window();
    empty.update(crate::choice_panel::set_up_power_modes);

    let (page, cx) = open(cx);

    assert!(mode_list_focused(&page, cx));
}

#[gpui_kit::test]
fn custom_says_a_curve_is_saved_until_it_is_the_one_running(cx: &mut TestAppContext) {
    // A way back is needed before curves can run.
    learned(cx);
    let (_, cx) = open(cx);
    let curve = alien_core::SavedCurve {
        fan: 0,
        sensor: 0,
        sensor_name: "CPU Internal Thermistor".into(),
        curve: alien_core::CurveData::check(vec![(0, 0), (100, 100)]),
    };

    cx.update(|_, cx| service::send(Request::ChangeCurves(vec![curve]), cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("card-note").is_some());

    cx.update(|_, cx| service::send(Request::EnableControl, cx));
    cx.run_until_parked();
    cx.update(|_, cx| service::send(Request::ApplyPowerMode { index: 1 }, cx));
    until(cx, |control| {
        control.return_mode().is_some() && !control.in_flight()
    });
    own_curves(cx);
    until(cx, |control| control.curves_confirmed());
    assert!(cx.debug_bounds("card-note").is_none());
}
