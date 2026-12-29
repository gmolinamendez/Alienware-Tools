//! The control session when the tool fails under it. The fan loop is a real
//! thread, so what it does is waited for.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread;
use std::time::Instant;

use alien_backend::{Command, CoolingControl, PlanBoost, PlanWrite, ThermalWriter, Written};
use alien_core::{CurveData, FanCurve, PowerMode, SavedCurve};
use gpui_kit::{Empty, WindowHandle};

use super::config::passes;
use super::control::sleep;
use super::*;
use crate::components::simple_choices::SimpleChoice;
use crate::service::control::messages;
use crate::service::timing::SLEEP_WAIT;
use crate::service::{Control, LastWrite, LightPhase, Phase, Setting, WriteOutcome};
use crate::tray::attention::Attention;

const DEADLINE: Duration = Duration::from_secs(20);

/// The mock, with a tool that can go missing, refuse writes or panic.
#[derive(Default)]
struct Faulty {
    mock: MockBackend,
    gone: AtomicBool,
    refuses: AtomicBool,
    panics: AtomicBool,
    /// The state cannot be read, except by the fan loop and its checks.
    blind: AtomicBool,
    polls: AtomicU32,
}

impl Faulty {
    fn check(&self) -> Result<(), BackendError> {
        assert!(!self.panics.load(Ordering::SeqCst), "the tool panics");
        if self.gone.load(Ordering::SeqCst) {
            return Err(BackendError::Unavailable);
        }
        Ok(())
    }

    fn check_write(&self) -> Result<(), BackendError> {
        self.check()?;
        if self.refuses.load(Ordering::SeqCst) {
            return Err(BackendError::Unavailable);
        }
        Ok(())
    }

    fn mode(&self) -> Option<u8> {
        let read = self.mock.thermal_snapshot().ok()?;
        read.power_mode.map(|mode| mode.raw)
    }
}

impl ReadBackend for Faulty {
    fn capabilities(&self) -> Result<Capabilities, BackendError> {
        self.check()?;
        self.mock.capabilities()
    }

    fn thermal_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        self.polls.fetch_add(1, Ordering::SeqCst);
        // Polls run on the test's own thread, where a panic would fail the
        // test instead of reaching the session.
        let panicking = self.panics.load(Ordering::SeqCst);
        if panicking || self.gone.load(Ordering::SeqCst) || self.blind.load(Ordering::SeqCst) {
            return Err(BackendError::Unavailable);
        }
        self.mock.thermal_snapshot()
    }

    fn lighting_inventory(&self) -> Result<LightingInventory, BackendError> {
        self.mock.lighting_inventory()
    }
}

impl ThermalWriter for Faulty {
    fn write(&self, command: &Command) -> Result<Written, BackendError> {
        self.check_write()?;
        self.mock.write(command)
    }

    fn plan_boost(&self, plan: Option<&str>) -> Result<PlanBoost, BackendError> {
        self.check()?;
        self.mock.plan_boost(plan)
    }

    fn write_plan(&self, write: &PlanWrite) -> Result<(), BackendError> {
        self.check_write()?;
        self.mock.write_plan(write)
    }

    fn settled_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        self.check()?;
        self.mock.settled_snapshot()
    }

    fn loop_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        self.check()?;
        self.mock.loop_snapshot()
    }

    fn max_read_time(&self) -> Duration {
        self.mock.max_read_time()
    }

    fn g_mode_return_index(&self) -> u8 {
        self.mock.g_mode_return_index()
    }
}

fn read<T>(cx: &mut TestAppContext, what: impl FnOnce(&Control) -> T) -> T {
    cx.update(|cx| what(state(cx).read(cx).control()))
}

fn until(cx: &mut TestAppContext, true_now: impl Fn(&Control) -> bool) -> Result<(), BoxError> {
    let asked = Instant::now();
    loop {
        pass(Duration::from_millis(200), cx);
        if read(cx, &true_now) {
            return Ok(());
        }
        if asked.elapsed() > DEADLINE {
            return Err(read(cx, |control| format!("{control:?}")).into());
        }
        thread::sleep(Duration::from_millis(5));
    }
}

fn ask(request: Request, cx: &mut TestAppContext) {
    cx.update(|cx| send(request, cx));
    cx.run_until_parked();
}

fn curves() -> Result<Vec<SavedCurve>, BackendError> {
    let read = MockBackend::default().thermal_snapshot()?;
    let sensor_name = read.temperatures[0].name.clone();
    let curve = |fan| SavedCurve {
        fan,
        sensor: 0,
        sensor_name: sensor_name.clone(),
        curve: CurveData::Usable(FanCurve::default()),
    };
    Ok((0..2).map(curve).collect())
}

fn confirmed(control: &Control, setting: Setting) -> bool {
    matches!(
        control.last_write(),
        Some(LastWrite {
            setting: written,
            outcome: WriteOutcome::Confirmed,
        }) if *written == setting
    )
}

/// Control on, a normal mode to return to.
fn ready(cx: &mut TestAppContext) -> Arc<Faulty> {
    let backend = Arc::new(Faulty::default());
    let shared = backend.clone();
    cx.update(|cx| {
        crate::backend::init_with_writer(shared, cx);
        crate::backend::set_light_writer(Arc::new(MockBackend::default()), cx);
        crate::service::init(None, cx);
        crate::service::single_copy_held(cx);
    });
    cx.run_until_parked();
    ask(Request::EnableControl, cx);
    ask(Request::ApplyPowerMode { index: 1 }, cx);
    backend
}

fn running(cx: &mut TestAppContext) -> Result<Arc<Faulty>, BoxError> {
    let backend = ready(cx);
    ask(Request::ApplyCurves(curves()?), cx);
    until(cx, |control| confirmed(control, Setting::Curves))?;
    Ok(backend)
}

fn stuck(control: &Control) -> bool {
    matches!(control.phase(), Phase::StuckInManual { .. })
}

fn gave_up(control: &Control) -> bool {
    stuck(control) && !control.curves_running() && !control.in_flight()
}

/// How a mode change gets stuck.
#[derive(Clone, Copy)]
enum Stuck {
    /// The loop had ended by itself, and then a mode was chosen.
    BeforeTheChange,
    /// The machine refuses the change and everything after it.
    DuringTheChange,
}

fn stuck_changing(how: Stuck, cx: &mut TestAppContext) -> Result<Arc<Faulty>, BoxError> {
    let backend = running(cx)?;
    match how {
        Stuck::BeforeTheChange => {
            backend.gone.store(true, Ordering::SeqCst);
            until(cx, stuck)?;
            ask(Request::ApplyPowerMode { index: 1 }, cx);
        }
        Stuck::DuringTheChange => {
            backend.refuses.store(true, Ordering::SeqCst);
            ask(Request::ApplyPowerMode { index: 1 }, cx);
            until(cx, stuck)?;
        }
    }
    // Shown as stuck, and the change is not called done.
    assert!(!read(cx, |control| confirmed(control, Setting::PowerMode)));
    assert!(!read(cx, Control::in_flight));
    Ok(backend)
}

fn recovers(backend: &Faulty) {
    backend.gone.store(false, Ordering::SeqCst);
    backend.refuses.store(false, Ordering::SeqCst);
}

fn disable_case(how: Stuck, cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = stuck_changing(how, cx)?;

    ask(Request::DisableControl, cx);
    until(cx, gave_up)?;

    // Another restore is allowed.
    recovers(&backend);
    ask(Request::DisableControl, cx);
    until(cx, |control| control.phase() == Phase::Off)?;
    assert_ne!(backend.mode(), Some(PowerMode::MANUAL_RAW));
    Ok(())
}

fn close_case(how: Stuck, cx: &mut TestAppContext) -> Result<(), BoxError> {
    stuck_changing(how, cx)?;
    let window: WindowHandle<Empty> = cx.add_window(|_, _| Empty);

    let may_close = window.update(cx, |_, window, cx| {
        state(cx).update(cx, |service, cx| service.should_close(window, cx))
    })?;

    assert!(!may_close);
    cx.run_until_parked();
    until(cx, gave_up)?;
    // The failed disable keeps the window open.
    assert!(window.update(cx, |_, _, _| ()).is_ok());
    Ok(())
}

fn sleep_case(how: Stuck, cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = stuck_changing(how, cx)?;

    cx.update(|cx| state(cx).update(cx, |service, cx| service.end_now(SLEEP_WAIT, cx)));

    until(cx, gave_up)?;
    recovers(&backend);
    ask(Request::DisableControl, cx);
    until(cx, |control| control.phase() == Phase::Off)
}

macro_rules! cases {
    ($($test:ident: $case:ident, $how:ident;)*) => {$(
        #[gpui_kit::test]
        fn $test(cx: &mut TestAppContext) {
            passes($case(Stuck::$how, cx));
        }
    )*};
}

cases! {
    disable_reaches_a_loop_stuck_before_a_mode_change: disable_case, BeforeTheChange;
    disable_reaches_a_loop_stuck_in_a_mode_change: disable_case, DuringTheChange;
    closing_reaches_a_loop_stuck_before_a_mode_change: close_case, BeforeTheChange;
    closing_reaches_a_loop_stuck_in_a_mode_change: close_case, DuringTheChange;
    sleep_reaches_a_loop_stuck_before_a_mode_change: sleep_case, BeforeTheChange;
    sleep_reaches_a_loop_stuck_in_a_mode_change: sleep_case, DuringTheChange;
}

#[gpui_kit::test]
fn control_that_ends_by_itself_takes_the_light_confirmation(cx: &mut TestAppContext) {
    passes(lights_case(cx));
}

fn lights_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = running(cx)?;
    ask(Request::ReadLighting, cx);
    ask(Request::EnableLightWrites, cx);
    let phase = |cx: &mut TestAppContext| cx.update(|cx| state(cx).read(cx).light_phase());
    assert_eq!(phase(cx), LightPhase::On);

    backend.gone.store(true, Ordering::SeqCst);
    until(cx, stuck)?;

    assert_eq!(phase(cx), LightPhase::Off);
    Ok(())
}

#[gpui_kit::test]
fn a_tool_that_panics_leaves_the_session_usable(cx: &mut TestAppContext) {
    passes(panic_case(cx));
}

fn panic_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = running(cx)?;
    backend.panics.store(true, Ordering::SeqCst);
    until(cx, stuck)?;

    ask(Request::DisableControl, cx);

    until(cx, |control| {
        gave_up(control) && control.disable_result().is_some()
    })
}

/// Another program, going round the app.
fn other_program(backend: &Arc<Faulty>, index: usize) -> Result<(), Box<dyn std::error::Error>> {
    let other = CoolingControl::new(backend.clone());
    let (permit, _) = other.enable(false)?;
    other.set_power_mode(&permit, 1)?;
    other.set_power_mode(&permit, index)?;
    Ok(())
}

#[gpui_kit::test]
fn a_loop_that_ends_turns_control_off_and_is_let_go_of(cx: &mut TestAppContext) {
    passes(loop_end_case(cx));
}

fn loop_end_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = running(cx)?;

    other_program(&backend, 2)?;

    until(cx, |control| {
        control.phase() == Phase::Off && !control.curves_running()
    })?;
    // Reaped: a new loop starts.
    ask(Request::EnableControl, cx);
    ask(Request::ApplyPowerMode { index: 1 }, cx);
    ask(Request::ApplyCurves(curves()?), cx);
    until(cx, |control| confirmed(control, Setting::Curves))
}

#[gpui_kit::test]
fn nothing_polls_beside_the_loop(cx: &mut TestAppContext) {
    passes(no_polling_case(cx));
}

fn no_polling_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = running(cx)?;
    let before = backend.polls.load(Ordering::SeqCst);

    pass(Duration::from_secs(30), cx);

    assert_eq!(backend.polls.load(Ordering::SeqCst), before);
    Ok(())
}

#[gpui_kit::test]
fn a_report_from_before_a_sleep_is_discarded(cx: &mut TestAppContext) {
    passes(stale_report_case(cx));
}

fn stale_report_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = ready(cx);
    cx.update(|cx| send(Request::ApplyCurves(curves().unwrap_or_default()), cx));
    // The request is carried out, but its report is not yet taken in.
    let asked = Instant::now();
    while backend.mode() != Some(PowerMode::MANUAL_RAW) {
        cx.executor().tick();
        if asked.elapsed() > DEADLINE {
            return Err("the curves did not start".into());
        }
    }

    cx.update(sleep);
    cx.run_until_parked();

    assert_eq!(read(cx, Control::phase), Phase::Off);
    assert!(!read(cx, Control::curves_running));
    Ok(())
}

fn warns(control: &Control) -> bool {
    let message = messages::contents(control);
    message.is_some_and(|(text, _)| text.contains("the app did not set it"))
}

#[gpui_kit::test]
fn manual_mode_set_by_another_while_no_loop_runs_is_said(cx: &mut TestAppContext) {
    passes(noticed_case(cx));
}

fn noticed_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = ready(cx);
    pass(Duration::from_secs(10), cx);
    assert!(!read(cx, warns));

    other_program(&backend, 0)?;
    until(cx, warns)?;

    ask(Request::DismissControlMessage, cx);
    pass(Duration::from_secs(10), cx);
    assert!(!read(cx, warns));
    Ok(())
}

#[gpui_kit::test]
fn plain_manual_mode_is_refused(cx: &mut TestAppContext) {
    passes(refused_manual_case(cx));
}

fn refused_manual_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = ready(cx);
    let before = backend.mode();

    ask(Request::ApplyPowerMode { index: 0 }, cx);

    assert_eq!(backend.mode(), before);
    assert!(read(cx, |control| matches!(
        control.last_write(),
        Some(LastWrite {
            setting: Setting::PowerMode,
            outcome: WriteOutcome::NotStarted(_),
        })
    )));

    // Nothing was written, so manual mode set by another is still said.
    other_program(&backend, 0)?;
    until(cx, warns)
}

#[gpui_kit::test]
fn manual_mode_is_said_after_curves_were_left_unread(cx: &mut TestAppContext) {
    passes(unread_after_leaving_case(cx));
}

fn unread_after_leaving_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = running(cx)?;
    assert_eq!(read(cx, |control| control.mode_code(2)), None);
    backend.blind.store(true, Ordering::SeqCst);
    ask(Request::ApplyPowerMode { index: 2 }, cx);
    until(cx, |control| {
        confirmed(control, Setting::PowerMode) && !control.curves_running()
    })?;
    // Learned from the read-back of that write, not from a later read.
    assert_eq!(read(cx, Control::return_mode), backend.mode());
    assert_eq!(read(cx, |control| control.mode_code(2)), backend.mode());
    backend.blind.store(false, Ordering::SeqCst);

    other_program(&backend, 0)?;

    until(cx, warns)
}

#[gpui_kit::test]
fn curves_for_a_stuck_loop_are_refused_with_a_reason(cx: &mut TestAppContext) {
    passes(curves_while_stuck_case(cx));
}

fn curves_while_stuck_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = running(cx)?;
    backend.gone.store(true, Ordering::SeqCst);
    until(cx, stuck)?;

    ask(Request::ApplyCurves(curves()?), cx);

    let refused = read(cx, |control| {
        matches!(
            control.last_write(),
            Some(LastWrite {
                setting: Setting::Curves,
                outcome: WriteOutcome::NotStarted(_),
            })
        )
    });
    assert!(refused);
    Ok(())
}

/// How often the hidden window would be brought up from here on.
fn times_brought_up(attention: Attention, cx: &mut TestAppContext) -> Arc<AtomicU32> {
    let times = Arc::new(AtomicU32::new(0));
    let counted = times.clone();
    let mut attention = attention;
    cx.update(|cx| {
        cx.observe(&state(cx), move |service, cx| {
            if attention.needed(service.read(cx)).is_some() {
                counted.fetch_add(1, Ordering::SeqCst);
            }
        })
        .detach();
    });
    times
}

fn choose_from_the_menu(choice: SimpleChoice, cx: &mut TestAppContext) -> Arc<AtomicU32> {
    let mut attention = Attention::default();
    attention.chose();
    let times = times_brought_up(attention, cx);
    cx.update(|cx| crate::choice_panel::apply_now(choice, cx));
    cx.run_until_parked();
    times
}

#[gpui_kit::test]
fn a_failed_turn_off_brings_the_hidden_window_up_once(cx: &mut TestAppContext) {
    passes(failed_off_case(cx));
}

fn failed_off_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = running(cx)?;
    let times = times_brought_up(Attention::default(), cx);

    backend.refuses.store(true, Ordering::SeqCst);
    ask(Request::DisableControl, cx);
    until(cx, gave_up)?;
    pass(Duration::from_secs(30), cx);

    assert_eq!(times.load(Ordering::SeqCst), 1);
    Ok(())
}

#[gpui_kit::test]
fn a_menu_choice_that_fails_brings_the_hidden_window_up_once(cx: &mut TestAppContext) {
    passes(failed_choice_case(cx));
}

fn failed_choice_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = ready(cx);
    backend.refuses.store(true, Ordering::SeqCst);

    let times = choose_from_the_menu(SimpleChoice::MaximumFans, cx);
    until(cx, |control| {
        !control.in_flight() && control.last_write().is_some()
    })?;
    pass(Duration::from_secs(30), cx);

    assert_eq!(times.load(Ordering::SeqCst), 1);
    Ok(())
}

#[gpui_kit::test]
fn a_menu_choice_that_works_leaves_the_window_hidden(cx: &mut TestAppContext) {
    passes(working_choice_case(cx));
}

fn working_choice_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let _backend = ready(cx);

    let times = choose_from_the_menu(SimpleChoice::MaximumFans, cx);
    until(cx, |control| confirmed(control, Setting::Curves))?;

    assert_eq!(times.load(Ordering::SeqCst), 0);
    Ok(())
}

#[gpui_kit::test]
fn a_full_gaming_choice_that_fails_brings_the_hidden_window_up_once(cx: &mut TestAppContext) {
    passes(failed_gaming_case(cx));
}

fn failed_gaming_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = ready(cx);
    backend.refuses.store(true, Ordering::SeqCst);

    let times = choose_from_the_menu(SimpleChoice::FullGaming, cx);
    gaming_ended(cx)?;
    pass(Duration::from_secs(30), cx);

    assert_eq!(times.load(Ordering::SeqCst), 1);
    Ok(())
}

#[gpui_kit::test]
fn a_full_gaming_choice_that_works_is_done_with(cx: &mut TestAppContext) {
    passes(working_gaming_case(cx));
}

fn working_gaming_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = ready(cx);

    let times = choose_from_the_menu(SimpleChoice::FullGaming, cx);
    gaming_ended(cx)?;
    // A later failure is not the menu's: it was asked for in the window.
    backend.refuses.store(true, Ordering::SeqCst);
    ask(Request::ApplyPowerMode { index: 1 }, cx);
    pass(Duration::from_secs(30), cx);

    assert_eq!(times.load(Ordering::SeqCst), 0);
    Ok(())
}

fn gaming_ended(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let asked = Instant::now();
    while cx.update(|cx| state(cx).read(cx).last_full_gaming().is_none()) {
        if asked.elapsed() > DEADLINE {
            return Err("Full Gaming did not end".into());
        }
        pass(Duration::from_millis(200), cx);
        thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

/// One reading when a write ends, so the icon does not wait for the next one.
#[gpui_kit::test]
fn a_write_that_ends_while_hidden_is_read_once(cx: &mut TestAppContext) {
    let backend = ready(cx);
    cx.update(|cx| {
        state(cx).update(cx, |service, cx| service.set_window_visible(false, cx));
    });
    let polls = |cx: &mut TestAppContext| {
        let before = backend.polls.load(Ordering::SeqCst);
        ask(Request::ApplyPowerMode { index: 1 }, cx);
        backend.polls.load(Ordering::SeqCst) - before
    };
    let by_the_write = polls(cx);

    let mut attention = Attention::default();
    cx.update(|cx| {
        cx.observe(&state(cx), move |service, cx| {
            if attention.write_ended(service.read(cx)) {
                service.update(cx, |service, cx| service.read_now(cx));
            }
        })
        .detach();
    });

    assert_eq!(polls(cx), by_the_write + 1);
}
