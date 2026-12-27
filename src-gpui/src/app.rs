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
use crate::pages::{PageId, fans};
use crate::service::instance::{self, Instance};
use crate::service::options::Options;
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

const APP_NAME: &str = "Alienware Tools";
const KEY_CONTEXT: &str = "Shell";

/// Runs the app, unless a copy of it is already running on the same data.
pub fn start() -> ExitCode {
    let store = match Options::read(std::env::args_os().skip(1)) {
        Ok(options) => options.store(),
        Err(error) => {
            refuse(&error.to_string());
            return ExitCode::FAILURE;
        }
    };
    let path = store.as_ref().map(Store::path);
    let folder = path.as_deref().and_then(std::path::Path::parent);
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
        open(store, cx);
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

fn open(store: Option<Store>, cx: &mut App) {
    crate::backend::init(cx);
    crate::service::init(store, cx);
    bind_tab_keys(cx);
    crate::window::open_or_quit(APP_NAME, cx, |window, cx| {
        cx.new(|cx| Shell::new(window, cx))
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
        let shell = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            shell
                .update(cx, |shell, cx| shell.may_close(window, cx))
                .unwrap_or(true)
        });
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

    fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let fans = self.pages[PageId::Fans as usize].clone();
        let fans = fans.and_then(|page| page.downcast::<fans::Page>().ok());
        let curves = fans.is_some_and(|page| page.read(cx).has_curves());
        self.control
            .update(cx, |control, cx| control.may_close(curves, window, cx))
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
            .left("Mock backend: no hardware is read")
            .right(
                self.control
                    .update(cx, |ui, cx| ui.pill(cx).into_any_element()),
            );
        let notice = self.control.update(cx, |ui, cx| ui.notice(cx));
        let strip = (self.selected == PageId::Fans)
            .then(|| self.control.update(cx, |ui, cx| ui.enabled_strip(cx)))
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
            .children(notice)
            .children(crate::service::banner(cx))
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
    use crate::service::{Phase, Request};
    use gpui_kit::{TestAppContext, VisualTestContext};

    /// The shell in a window, set up the way `open` does it.
    fn shell(cx: &mut TestAppContext) -> (Entity<Shell>, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(cx);
            crate::backend::init(cx);
            crate::service::init(None, cx);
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

    #[gpui_kit::test]
    fn closing_with_control_on_turns_it_off_first(cx: &mut TestAppContext) {
        let (_, cx) = shell(cx);
        cx.update(|_, cx| {
            crate::service::single_copy_held(cx);
            crate::service::send(Request::EnableControl, cx);
        });
        cx.run_until_parked();
        let phase = |cx: &App| crate::service::state(cx).read(cx).control().phase();
        assert_eq!(cx.update(|_, cx| phase(cx)), Phase::On);

        assert!(!cx.simulate_close(), "closed with control still on");
        cx.run_until_parked();

        cx.cx.update(|cx| {
            assert_eq!(phase(cx), Phase::Off);
            assert!(cx.windows().is_empty(), "the window stayed open");
        });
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
