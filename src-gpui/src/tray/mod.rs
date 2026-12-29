//! The icon next to the clock. It keeps the app reachable while the window is
//! hidden, and asks the service for the same things as the window does.

mod menu;
/// The app runs on Windows only. Elsewhere there is never an icon.
#[cfg_attr(not(windows), path = "none.rs")]
mod win;

use gpui_kit::component::WindowExt as _;
use gpui_kit::{AnyWindowHandle, App, AppContext as _, Entity, Global, Window};

use self::menu::{Command, State};
use crate::choice_panel::{ChoicePanel, Custom, request_for};
use crate::components::simple_choices::SimpleChoice;
use crate::service::{self, Phase, Request};

const STILL_RUNNING: &str = "Alienware Tools is still running";
const HOW_TO_CLOSE: &str = "It stays next to the clock. To close it, right-click the icon and \
                            choose Exit.";

struct Tray {
    icon: win::Icon,
    window: AnyWindowHandle,
    /// Makes the same confirmations as the cards of the window.
    panel: Entity<ChoicePanel>,
    /// The window is hidden next to the clock.
    hidden: bool,
    said_still_running: bool,
    /// Manual mode would not go. The window comes up once when this starts.
    stuck: bool,
}

impl Global for Tray {}

/// Puts the icon up for this window. If Windows will not have it, the app
/// works as before and closing the window closes it.
pub fn init(window: &mut Window, cx: &mut App) {
    let state = read(cx);
    let asynchronous = cx.to_async();
    let on_command = move |command| {
        // Later, and not from inside the Windows procedure.
        asynchronous
            .spawn(async move |cx| cx.update(|cx| run(command, cx)))
            .detach();
    };
    let added = win::Icon::add(menu::hover_text(state), menu::entries(state), on_command);
    let icon = match added {
        Ok(icon) => icon,
        Err(error) => {
            eprintln!("Could not put an icon next to the clock: {error}");
            return;
        }
    };
    let panel = cx.new(|cx| ChoicePanel::new(Custom::OnFans, cx));
    cx.set_global(Tray {
        icon,
        window: window.window_handle(),
        panel,
        hidden: false,
        said_still_running: false,
        stuck: false,
    });
    let service = service::state(cx);
    service.update(cx, |service, _| service.keep_reading_while_hidden());
    cx.observe(&service, |_, cx| follow(cx)).detach();
    cx.on_app_quit(|cx| {
        // Without this Windows shows a dead icon until the mouse passes.
        if cx.has_global::<Tray>() {
            drop(cx.remove_global::<Tray>());
        }
        std::future::ready(())
    })
    .detach();
}

/// Hides the window in place of closing it, if the icon can bring it back.
pub fn hide_to_icon(window: &mut Window, cx: &mut App) -> bool {
    let up = cx
        .try_global::<Tray>()
        .is_some_and(|tray| tray.icon.is_up());
    // An exit under way asks its questions in the window.
    if !up || !keeps_running(cx) || service::state(cx).read(cx).is_closing() {
        return false;
    }
    win::hide_window(window);
    let tray = cx.global_mut::<Tray>();
    tray.hidden = true;
    if !std::mem::replace(&mut tray.said_still_running, true) {
        tray.icon.say(STILL_RUNNING, HOW_TO_CLOSE);
    }
    true
}

/// Brings the window forward, also when it is hidden.
pub fn show(window: &mut Window, cx: &mut App) {
    win::show_window(window);
    if cx.has_global::<Tray>() {
        cx.global_mut::<Tray>().hidden = false;
    }
}

fn run(command: Command, cx: &mut App) {
    let Some(tray) = cx.try_global::<Tray>() else {
        return;
    };
    let (handle, panel) = (tray.window, tray.panel.clone());
    let on = service::state(cx).read(cx).control().phase() == Phase::On;
    match command {
        Command::TurnControlOff => service::send(Request::DisableControl, cx),
        // With control on it was confirmed for this session: nothing to ask.
        Command::Choose(choice) if on && choice != SimpleChoice::Custom => {
            crate::choice_panel::apply_confirmed(choice, cx);
        }
        _ => {
            // Fails only if the window is closing.
            let _ = handle.update(cx, |_, window, cx| {
                show(window, cx);
                match command {
                    // One question at a time.
                    Command::Choose(choice) if !window.has_active_dialog(cx) => {
                        panel.update(cx, |panel, cx| panel.pick(choice, window, cx));
                    }
                    Command::Exit => service::close_for_real(window, cx),
                    _ => {}
                }
            });
        }
    }
}

/// Keeps the icon's text and menu in step with the service.
fn follow(cx: &mut App) {
    if !cx.has_global::<Tray>() {
        return;
    }
    let state = read(cx);
    let phase = service::state(cx).read(cx).control().phase();
    let stuck = matches!(phase, Phase::StuckInManual { .. });
    let tray = cx.global_mut::<Tray>();
    tray.icon
        .update(menu::hover_text(state), menu::entries(state));
    let began = stuck && !std::mem::replace(&mut tray.stuck, stuck);
    tray.stuck = stuck;
    let handle = tray.window;
    // The warning about manual mode is a dialog, which must be seen.
    if began && tray.hidden {
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| show(window, cx));
        });
    }
}

fn read(cx: &App) -> State {
    let service = service::state(cx);
    let service = service.read(cx);
    let control = service.control();
    let fresh = service.old_reading_age().is_none();
    let snapshot = service.telemetry().snapshot().filter(|_| fresh);
    let hottest = snapshot.and_then(|snapshot| {
        let degrees = snapshot.temperatures.iter().filter_map(|t| t.degrees());
        degrees.reduce(f32::max)
    });
    let busy = control.in_flight();
    let locked = SimpleChoice::ALL.map(|choice| {
        choice != SimpleChoice::Custom && (busy || !matches!(request_for(choice, cx), Some(Ok(_))))
    });
    State {
        in_force: fresh
            .then(|| crate::choice_panel::in_force_now(cx))
            .flatten(),
        locked,
        control_on: control.phase() == Phase::On,
        hottest,
    }
}

fn keeps_running(cx: &App) -> bool {
    let service = service::state(cx);
    let settings = &service.read(cx).config().config().settings;
    settings.application.keep_running_when_closed
}
