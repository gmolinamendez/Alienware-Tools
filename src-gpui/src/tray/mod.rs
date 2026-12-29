//! The icon next to the clock. It keeps the app reachable while the window is
//! hidden, and asks the service for the same things as the window does.

pub(crate) mod attention;
mod menu;
/// The app runs on Windows only. Elsewhere there is never an icon.
#[cfg_attr(not(windows), path = "none.rs")]
mod win;

use gpui_kit::component::WindowExt as _;
use gpui_kit::{AnyWindowHandle, App, AppContext as _, Entity, Global, Window};

use self::attention::{Attention, may_hide};
use self::menu::{Command, State};
use crate::app::{ShowFans, ShowOverview, ShowProfiles};
use crate::choice_panel::{ChoicePanel, Custom, request_for};
use crate::components::simple_choices::SimpleChoice;
use crate::pages::PageId;
use crate::service::{self, Phase, Request};

const STILL_RUNNING: &str = "Alienware Tools is still running";
const HOW_TO_CLOSE: &str = "It stays next to the clock. To close it, right-click the icon and \
                            choose Exit.";

/// Turning control off does not end a G-Mode the app did not turn on.
const FULL_GAMING_STAYS: &str = "The fans stay on Full Gaming. To stop it, choose Balanced or \
                                 press the G-Mode key on the keyboard.";
const MAXIMUM_STAYS: &str = "The fans stay on Maximum fans until you turn control off or choose \
                             Exit.";

struct Tray {
    icon: win::Icon,
    window: AnyWindowHandle,
    /// Makes the same confirmations as the cards of the window.
    panel: Entity<ChoicePanel>,
    /// The window is hidden next to the clock.
    hidden: bool,
    said_still_running: bool,
    /// What makes the hidden window come up.
    attention: Attention,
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
        attention: Attention::default(),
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
    let service = service::state(cx);
    let service = service.read(cx);
    let (closing, phase) = (service.is_closing(), service.control().phase());
    if !may_hide(up, keeps_running(cx), closing, phase) {
        return false;
    }
    let running = crate::choice_panel::choice_in_force(cx)
        .and_then(|choice| still_running(choice, phase == Phase::On));
    win::hide_window(window);
    let tray = cx.global_mut::<Tray>();
    tray.hidden = true;
    // Once says how to close. What keeps the fans busy is said every time.
    let first = !std::mem::replace(&mut tray.said_still_running, true);
    if first || running.is_some() {
        let message = match running {
            Some(running) => format!("{running} {HOW_TO_CLOSE}"),
            None => HOW_TO_CLOSE.to_owned(),
        };
        tray.icon.say(STILL_RUNNING, &message);
    }
    true
}

/// What the fans go on doing behind the hidden window. Nothing to say of the
/// choices where the computer runs them as usual. G-Mode may be on without
/// control, turned on by its key; the rest runs only while control is on.
fn still_running(choice: SimpleChoice, control_on: bool) -> Option<&'static str> {
    match choice {
        SimpleChoice::FullGaming => Some(FULL_GAMING_STAYS),
        SimpleChoice::MaximumFans if control_on => Some(MAXIMUM_STAYS),
        SimpleChoice::Custom if control_on => Some("The fans keep following your curve."),
        _ => None,
    }
}

/// Brings the window forward, also when it is hidden.
pub fn show(window: &mut Window, cx: &mut App) {
    win::show_window(window);
    if cx.has_global::<Tray>() {
        cx.global_mut::<Tray>().hidden = false;
    }
}

/// Brings a hidden window up on the page that says what is wrong, not on the
/// one it was hidden on.
fn bring_up(page: PageId, window: &mut Window, cx: &mut App) {
    show(window, cx);
    match page {
        PageId::Fans => window.dispatch_action(Box::new(ShowFans), cx),
        PageId::Profiles => window.dispatch_action(Box::new(ShowProfiles), cx),
        _ => window.dispatch_action(Box::new(ShowOverview), cx),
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
            choose(choice, handle, cx);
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

/// Applies a choice with no question. If it cannot be sent any more, the
/// window comes up and shows why.
fn choose(choice: SimpleChoice, handle: AnyWindowHandle, cx: &mut App) {
    let service = service::state(cx).read(cx);
    let busy = service.control().in_flight() || service.full_gaming_running();
    if busy || !matches!(request_for(choice, cx), Some(Ok(_))) {
        let _ = handle.update(cx, |_, window, cx| show(window, cx));
        return;
    }
    cx.global_mut::<Tray>().attention.chose();
    crate::choice_panel::apply_now(choice, cx);
}

/// Keeps the icon's text and menu in step with the service.
fn follow(cx: &mut App) {
    if !cx.has_global::<Tray>() {
        return;
    }
    let state = read(cx);
    // Taken out and put back: the service is read while it is updated.
    let mut attention = std::mem::take(&mut cx.global_mut::<Tray>().attention);
    let service = service::state(cx).read(cx);
    let needed = attention.needed(service);
    let written = attention.write_ended(service);
    let tray = cx.global_mut::<Tray>();
    tray.icon
        .update(menu::hover_text(state), menu::entries(state));
    tray.attention = attention;
    let (handle, hidden) = (tray.window, tray.hidden);
    // Hidden, the next reading may be a while off. The mark should not wait.
    if written && hidden {
        cx.defer(|cx| service::state(cx).update(cx, |service, cx| service.read_now(cx)));
    }
    if let Some(page) = needed.filter(|_| hidden) {
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| bring_up(page, window, cx));
        });
    }
}

fn read(cx: &App) -> State {
    let service = service::state(cx);
    let service = service.read(cx);
    let control = service.control();
    let fresh = service.old_reading_age().is_none();
    let snapshot = service.telemetry().snapshot().filter(|_| fresh);
    let hottest = snapshot.and_then(|snapshot| menu::hottest(&snapshot.temperatures));
    let busy = control.in_flight() || service.full_gaming_running();
    let locked = SimpleChoice::ALL.map(|choice| {
        choice != SimpleChoice::Custom && (busy || !matches!(request_for(choice, cx), Some(Ok(_))))
    });
    State {
        in_force: fresh
            .then(|| crate::choice_panel::choice_in_force(cx))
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

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;
    use crate::app::{Shell, ShowSettings};

    #[test]
    fn closing_to_the_icon_names_only_what_keeps_the_fans_busy() {
        for control_on in [true, false] {
            assert_eq!(still_running(SimpleChoice::Quiet, control_on), None);
            assert_eq!(still_running(SimpleChoice::Balanced, control_on), None);
            // G-Mode stays whether or not the app turned it on.
            assert_eq!(
                still_running(SimpleChoice::FullGaming, control_on),
                Some(FULL_GAMING_STAYS)
            );
        }
        assert_eq!(
            still_running(SimpleChoice::MaximumFans, true),
            Some(MAXIMUM_STAYS)
        );
        assert!(still_running(SimpleChoice::Custom, true).is_some());
        assert_eq!(still_running(SimpleChoice::Custom, false), None);
    }

    #[gpui_kit::test]
    fn a_window_brought_up_for_a_problem_leaves_the_page_it_was_hidden_on(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(cx);
            crate::backend::init(cx);
            crate::service::init(None, cx);
        });
        let (shell, cx) = cx.add_window_view(Shell::new);
        cx.run_until_parked();

        for page in [PageId::Fans, PageId::Overview, PageId::Profiles] {
            cx.update(|window, cx| window.dispatch_action(Box::new(ShowSettings), cx));
            cx.run_until_parked();
            shell.update(cx, |shell, _| {
                assert_eq!(shell.selected(), PageId::Settings)
            });

            cx.update(|window, cx| bring_up(page, window, cx));
            cx.run_until_parked();

            shell.update(cx, |shell, _| assert_eq!(shell.selected(), page));
        }
    }
}
