//! Window frame: title bar, tabs, the current page and the status bar.

use std::process::ExitCode;

use alien_store::Store;
use gpui_kit::component::status_bar::StatusBar;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, TitleBar};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyView, App, Context, Entity, FocusHandle, KeyBinding, SharedString, Subscription, Window,
    actions, div,
};

use crate::control_ui::ControlUi;
use crate::pages::PageId;
use crate::service::Phase;
use crate::service::helper::{self, Guardian};
use crate::service::instance::{self, Instance};
use crate::service::options::{Options, Tools};
use crate::theme::size::*;

actions!(
    shell,
    [
        ShowOverview,
        ShowFans,
        ShowLighting,
        ShowProfiles,
        ShowSettings
    ]
);

const APP_NAME: &str = "Alienware Tools (preview)";
const KEY_CONTEXT: &str = "Shell";

/// Runs the app, unless a copy of it is already running on the same data.
pub fn start() -> ExitCode {
    let app = std::env::current_exe().ok();
    // The installed app runs as administrator: before anything else, it must
    // be where only an administrator can change it and the tools beside it.
    if cfg!(feature = "packaged")
        && let Err(error) = crate::place::check_installed(app.as_deref())
    {
        refuse(&error.to_string());
        return ExitCode::FAILURE;
    }
    let read = Options::read(std::env::args_os().skip(1)).and_then(|options| {
        let tools = options.tools(app.as_deref())?;
        Ok((tools, options.store(), options.watches()))
    });
    let (tools, store, watches) = match read {
        Ok(read) => read,
        Err(error) => {
            refuse(&error.to_string());
            return ExitCode::FAILURE;
        }
    };
    let path = store.as_ref().map(Store::path);
    let folder = path.as_deref().and_then(std::path::Path::parent);
    // Never the single copy: it only watches the one that started it.
    if watches {
        return helper::watch(tools, folder);
    }
    // For real hardware only: the mock has no fans to leave behind.
    let guardian = match (&tools, &app, folder) {
        (Some(tools), Some(app), Some(folder)) => Some(Guardian::new(app, tools, folder)),
        _ => None,
    };
    let guard = match folder.map(instance::claim) {
        Some(Ok(Instance::Second)) => return ExitCode::SUCCESS,
        Some(Ok(Instance::First(guard))) => Some(guard),
        // Still worth opening: nothing is written without being asked.
        Some(Err(error)) => {
            eprintln!("Could not check for a running copy: {error}");
            None
        }
        None => None,
    };
    crate::window::run(move |cx| {
        let single_copy = guard.is_some();
        if let Some(guard) = guard {
            instance::watch(guard, cx);
        }
        open(store, tools, guardian, cx);
        if single_copy {
            crate::service::single_copy_held(cx);
        }
    })
}

/// Says why the app will not start. A release build has no console, so it
/// also opens a window and waits for it to be closed. A debug build ends at
/// once, so scripted runs use that.
fn refuse(reason: &str) {
    let message = format!("Not started: {reason}");
    eprintln!("{message}");
    if !cfg!(debug_assertions) {
        crate::window::show_message(APP_NAME, message);
    }
}

fn open(store: Option<Store>, tools: Option<Tools>, guardian: Option<Guardian>, cx: &mut App) {
    match tools {
        Some(tools) => crate::backend::init_hardware(tools, cx),
        None => crate::backend::init(cx),
    }
    if let Some(guardian) = guardian {
        crate::backend::set_guardian(guardian, cx);
    }
    crate::service::init(store, cx);
    bind_tab_keys(cx);
    crate::window::open_or_quit(APP_NAME, cx, |window, cx| {
        let shell = cx.new(|cx| Shell::new(window, cx));
        crate::tray::init(window, cx);
        shell
    });
}

fn bind_tab_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-1", ShowOverview, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-2", ShowFans, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-3", ShowLighting, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-4", ShowProfiles, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-5", ShowSettings, Some(KEY_CONTEXT)),
    ]);
}

pub struct Shell {
    focus: FocusHandle,
    selected: PageId,
    /// Each page is built the first time it is shown.
    pages: [Option<AnyView>; PageId::ALL.len()],
    control: Entity<ControlUi>,
    _restore_focus: Subscription,
    _service_changed: Subscription,
    _control_changed: Subscription,
}

impl Shell {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        // Without this the tab shortcuts stop working when the focused
        // control leaves the window, for example with its page.
        let restore_focus =
            cx.on_focus_lost(window, |shell, window, cx| shell.focus.focus(window, cx));
        crate::service::watch_window(window, cx);
        let service_changed = cx.observe(&crate::service::state(cx), |_, _, cx| cx.notify());
        let control = cx.new(|cx| ControlUi::new(window, cx));
        let control_changed = cx.observe(&control, |_, _, cx| cx.notify());
        let mut shell = Self {
            focus,
            selected: PageId::Overview,
            pages: Default::default(),
            control,
            _control_changed: control_changed,
            _restore_focus: restore_focus,
            _service_changed: service_changed,
        };
        shell.show(PageId::Overview, window, cx);
        shell
    }

    pub fn selected(&self) -> PageId {
        self.selected
    }

    fn show(&mut self, page: PageId, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = page;
        self.pages[page as usize].get_or_insert_with(|| page.build(window, cx));
        cx.notify();
    }

    fn tab_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        TabBar::new("pages")
            .underline()
            // Large is the size with 14 px text, the design's body size.
            .large()
            .h(TAB_BAR_HEIGHT)
            .px(SPACE_4)
            .selected_index(self.selected as usize)
            .children(PageId::ALL.map(|page| Tab::new().label(SharedString::from(page.title()))))
            .on_click(cx.listener(|shell, index: &usize, window, cx| {
                if let Some(page) = PageId::ALL.get(*index) {
                    shell.show(*page, window, cx);
                }
            }))
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = TitleBar::new().h(TITLE_BAR_HEIGHT).child(APP_NAME);
        let status = StatusBar::new()
            .h(STATUS_BAR_HEIGHT)
            .text_size(TYPE_LABEL)
            .text_color(cx.theme().muted_foreground)
            .left(crate::backend::description(cx))
            .right(
                self.control
                    .update(cx, |ui, cx| ui.pill(cx).into_any_element()),
            );
        // One strip at a time, and the service's comes first.
        let problem = crate::service::banner(cx);
        // On the pages with the choices, so that what turns control on or off is
        // beside them. While control is on it shows also under a problem: turning
        // control off must not be hidden by one.
        let beside_choices = matches!(self.selected, PageId::Overview | PageId::Fans);
        let on = crate::service::state(cx).read(cx).control().phase() == Phase::On;
        let strip = (beside_choices && (problem.is_none() || on))
            .then(|| self.control.update(cx, |ui, cx| ui.strip(cx)))
            .flatten();

        div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|shell, _: &ShowOverview, window, cx| {
                shell.show(PageId::Overview, window, cx)
            }))
            .on_action(
                cx.listener(|shell, _: &ShowFans, window, cx| shell.show(PageId::Fans, window, cx)),
            )
            .on_action(cx.listener(|shell, _: &ShowLighting, window, cx| {
                shell.show(PageId::Lighting, window, cx)
            }))
            .on_action(cx.listener(|shell, _: &ShowProfiles, window, cx| {
                shell.show(PageId::Profiles, window, cx)
            }))
            .on_action(cx.listener(|shell, _: &ShowSettings, window, cx| {
                shell.show(PageId::Settings, window, cx)
            }))
            .size_full()
            .flex()
            .flex_col()
            .child(title)
            .child(self.tab_bar(cx))
            .children(problem)
            .children(strip)
            .child(
                div()
                    .id("page")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(self.pages[self.selected as usize].clone()),
            )
            .child(status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{TestAppContext, VisualTestContext};
    use std::time::{Duration, Instant};

    use gpui_kit::Modifiers;

    use crate::choice_panel::{ChoicePanel, Custom, request_for};
    use crate::components::simple_choices::SimpleChoice;
    use crate::service::{self, Request};

    /// The shell in a window, set up the way `open` does it.
    fn shell(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
        shell_saving(None, cx)
    }

    fn shell_saving(
        store: Option<Store>,
        cx: &mut TestAppContext,
    ) -> (Entity<Shell>, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(cx);
            crate::backend::init(cx);
            crate::service::init(store, cx);
            bind_tab_keys(cx);
        });
        cx.add_window_view(Shell::new)
    }

    #[gpui_kit::test]
    fn control_and_number_switches_tabs(cx: &mut TestAppContext) {
        let (shell, cx) = shell(cx);
        cx.run_until_parked();

        cx.simulate_keystrokes("ctrl-3");
        shell.update(cx, |shell, _| {
            assert_eq!(shell.selected(), PageId::Lighting)
        });
    }

    #[gpui_kit::test]
    fn shortcuts_still_work_after_the_focused_control_is_gone(cx: &mut TestAppContext) {
        let (shell, cx) = shell(cx);
        cx.run_until_parked();

        // A handle that no element tracks stands for a control on a page that
        // has just been closed.
        cx.update(|window, cx| cx.focus_handle().focus(window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("ctrl-3");
        shell.update(cx, |shell, _| {
            assert_eq!(shell.selected(), PageId::Lighting)
        });
    }

    /// Waits for what the control session does on its own thread.
    fn until(cx: &mut VisualTestContext, done: impl Fn(&crate::service::Service) -> bool) {
        let asked = Instant::now();
        loop {
            cx.executor().advance_clock(Duration::from_millis(200));
            cx.run_until_parked();
            if cx.update(|_, cx| done(service::state(cx).read(cx))) {
                return;
            }
            assert!(
                asked.elapsed() < Duration::from_secs(20),
                "it did not happen"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn press(button: &'static str, cx: &mut VisualTestContext) {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let Some(bounds) = cx.debug_bounds(button) else {
            panic!("no {button}");
        };
        cx.simulate_click(bounds.center(), Modifiers::none());
        cx.run_until_parked();
    }

    /// A first start: no power mode is known, so no card leads out of Full Gaming.
    #[gpui_kit::test]
    fn overview_leaves_full_gaming_on_a_first_start(cx: &mut TestAppContext) {
        // A settings file, so that no banner about saving takes the strip's place.
        let folder = std::env::temp_dir().join(format!("alien-strip-{}", std::process::id()));
        cx.executor().allow_parking();
        let (shell, cx) = shell_saving(Some(Store::new(folder.clone())), cx);
        cx.run_until_parked();
        cx.update(|_, cx| service::single_copy_held(cx));
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert!(cx.debug_bounds("strip-turn-on").is_some());
        cx.update(|_, cx| service::send(Request::EnableControl, cx));
        until(cx, |service| service.control().phase() == Phase::On);
        cx.update(|_, cx| service::send(Request::ApplyFullGaming, cx));
        let g_mode = |service: &crate::service::Service, on| {
            let snapshot = service.telemetry().snapshot();
            snapshot.is_some_and(|snapshot| snapshot.g_mode == Some(on))
        };
        until(cx, |service| {
            g_mode(service, true) && !service.full_gaming_running()
        });

        let now = cx.update(|_, cx| {
            for choice in [SimpleChoice::Quiet, SimpleChoice::Balanced] {
                assert!(matches!(request_for(choice, cx), Some(Err(_))));
            }
            let panel = cx.new(|cx| ChoicePanel::new(Custom::OnFans, cx));
            panel.read(cx).now(cx)
        });
        assert_eq!(
            now,
            "Now: Full Gaming. To leave, turn control off. If the fans stay loud, press the G-Mode \
             key on the keyboard."
        );
        shell.update(cx, |shell, _| {
            assert_eq!(shell.selected(), PageId::Overview)
        });
        press("strip-turn-off", cx);

        until(cx, |service| {
            service.control().phase() == Phase::Off && g_mode(service, false)
        });
        let _ = std::fs::remove_dir_all(folder);
    }

    /// With both modes known a card leads out, also while it cannot be pressed.
    #[gpui_kit::test]
    fn a_running_write_does_not_say_to_turn_control_off(cx: &mut TestAppContext) {
        let (_shell, cx) = shell(cx);
        cx.run_until_parked();
        cx.update(|_, cx| {
            service::single_copy_held(cx);
            service::send(Request::EnableControl, cx);
        });
        until(cx, |service| service.control().phase() == Phase::On);
        let count = cx.update(|_, cx| {
            let service = service::state(cx);
            let capabilities = service.read(cx).telemetry().capabilities();
            capabilities.map_or(0, |known| known.power_state_count)
        });
        for index in 1..count {
            cx.update(|_, cx| service::send(Request::ApplyPowerMode { index }, cx));
            until(cx, |service| !service.control().in_flight());
        }
        cx.update(|_, cx| service::send(Request::ApplyFullGaming, cx));
        until(cx, |service| {
            let snapshot = service.telemetry().snapshot();
            snapshot.is_some_and(|snapshot| snapshot.g_mode == Some(true))
                && !service.full_gaming_running()
                && !service.control().in_flight()
        });

        let now = cx.update(|_, cx| {
            service::send(Request::ApplyPowerMode { index: 1 }, cx);
            assert!(service::state(cx).read(cx).control().in_flight());
            let panel = cx.new(|cx| ChoicePanel::new(Custom::OnFans, cx));
            panel.read(cx).now(cx)
        });

        assert_eq!(now, "Now: Full Gaming");
    }

    #[gpui_kit::test]
    fn pages_are_built_on_first_open_only(cx: &mut TestAppContext) {
        let (shell, cx) = shell(cx);
        let built = |shell: &Shell| shell.pages.iter().filter(|page| page.is_some()).count();

        shell.update(cx, |shell, _| assert_eq!(built(shell), 1));
        shell.update_in(cx, |shell, window, cx| shell.show(PageId::Fans, window, cx));
        shell.update_in(cx, |shell, window, cx| shell.show(PageId::Fans, window, cx));
        shell.update(cx, |shell, _| {
            assert_eq!(shell.selected(), PageId::Fans);
            assert_eq!(built(shell), 2);
        });
    }
}
