//! Platform setup shared by the app and the component gallery.

use std::process::ExitCode;

use gpui_kit::assets::AllAssets;
use gpui_kit::component::{ActiveTheme as _, TitleBar};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Bounds, Context, SharedString, Window, WindowBounds, WindowOptions, div, px, size,
};

use crate::theme::{self, size::*};

/// Options for a window that draws its own title bar.
pub fn options(title: &str, cx: &mut App) -> WindowOptions {
    let mut options = TitleBar::window_options();
    if let Some(titlebar) = options.titlebar.as_mut() {
        titlebar.title = Some(title.to_string().into());
    }
    options.window_bounds = Some(WindowBounds::Windowed(Bounds::centered(
        None,
        size(WINDOW_WIDTH, WINDOW_HEIGHT),
        cx,
    )));
    options.window_min_size = Some(size(WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT));
    options
}

/// Starts GPUI with the Direct3D 11 renderer and lets `open` create the first
/// window. The process ends when the last window closes.
#[cfg(windows)]
pub fn run(open: impl FnOnce(&mut App) + 'static) -> ExitCode {
    use std::rc::Rc;

    let platform = match gpui_platform_windows::WindowsPlatform::new(false) {
        Ok(platform) => platform,
        Err(error) => {
            eprintln!("Could not start the Windows platform: {error}");
            return ExitCode::FAILURE;
        }
    };
    gpui_kit::Application::with_platform(Rc::new(platform))
        // The default icon set lacks the lock, and a missing icon is blank.
        .with_assets(AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            theme::init(cx);
            follow_motion_setting(cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            open(cx);
        });
    ExitCode::SUCCESS
}

/// Turns animations off when Windows says so. Read once, at startup.
#[cfg(windows)]
fn follow_motion_setting(cx: &mut App) {
    use windows::UI::ViewManagement::UISettings;

    let animations = UISettings::new().and_then(|settings| settings.AnimationsEnabled());
    apply_motion_setting(animations, cx);
}

/// If the setting cannot be read, animations stay on and the app starts.
#[cfg(windows)]
fn apply_motion_setting(animations: windows::core::Result<bool>, cx: &mut App) {
    match animations {
        Ok(enabled) => cx.set_reduce_motion(!enabled),
        Err(error) => eprintln!("Could not read the Windows animation setting: {error}"),
    }
}

#[cfg(not(windows))]
pub fn run(_open: impl FnOnce(&mut App) + 'static) -> ExitCode {
    eprintln!("Alienware Tools runs on Windows only");
    ExitCode::FAILURE
}

/// Opens a window and quits with a message if that fails, so no invisible
/// process is left behind.
pub fn open_or_quit<V: gpui_kit::Render>(
    title: &str,
    cx: &mut App,
    build: impl FnOnce(&mut gpui_kit::Window, &mut App) -> gpui_kit::Entity<V> + 'static,
) {
    let options = options(title, cx);
    open_window_or_quit(options, cx, build);
}

fn open_window_or_quit<V: gpui_kit::Render>(
    options: WindowOptions,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> gpui_kit::Entity<V> + 'static,
) {
    let opening = gpui_kit::open_window(options, cx, build);
    cx.spawn(async move |cx| {
        if let Err(error) = opening.await {
            eprintln!("Could not open the window: {error}");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
}

/// A small window that only says something, for when the app will not start
/// and there is no console to say it in. Returns once it is closed.
pub fn show_message(title: &'static str, message: String) {
    // The exit code is the caller's to choose.
    let _ = run(move |cx| {
        let mut options = options(title, cx);
        let bounds = Bounds::centered(None, size(MESSAGE_WIDTH, MESSAGE_HEIGHT), cx);
        options.window_bounds = Some(WindowBounds::Windowed(bounds));
        options.window_min_size = None;
        let view = move |_: &mut Window, cx: &mut App| {
            cx.new(|_| Message {
                title,
                message: message.into(),
            })
        };
        open_window_or_quit(options, cx, view);
    });
}

const MESSAGE_WIDTH: gpui_kit::Pixels = px(560.);
const MESSAGE_HEIGHT: gpui_kit::Pixels = px(200.);

struct Message {
    title: &'static str,
    message: SharedString,
}

impl Render for Message {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = div().p(SPACE_4).child(self.message.clone());
        div()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(TitleBar::new().h(TITLE_BAR_HEIGHT).child(self.title))
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::AssetSource as _;
    use gpui_kit::assets::IconName;

    use super::*;

    #[cfg(windows)]
    #[gpui_kit::test]
    fn motion_follows_the_setting_and_survives_a_failed_read(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            let failed = windows::core::Error::from_hresult(windows::core::HRESULT(-1));
            apply_motion_setting(Err(failed), cx);
            assert!(!cx.reduce_motion());
            apply_motion_setting(Ok(false), cx);
            assert!(cx.reduce_motion());
            apply_motion_setting(Ok(true), cx);
            assert!(!cx.reduce_motion());
        });
    }

    #[test]
    fn icons_used_by_the_shell_are_embedded() {
        for icon in [
            IconName::Lock,
            IconName::LockOpen,
            IconName::Info,
            IconName::TriangleAlert,
            IconName::LayoutDashboard,
            IconName::Fan,
            IconName::Lightbulb,
            IconName::Users,
            IconName::Settings,
        ] {
            let path = icon.path();
            assert!(
                matches!(AllAssets.load(&path), Ok(Some(_))),
                "{path} is missing"
            );
        }
    }
}
