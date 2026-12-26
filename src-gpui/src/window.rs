//! Platform setup shared by the app and the component gallery.

use std::process::ExitCode;

use gpui_kit::assets::AllAssets;
use gpui_kit::component::TitleBar;
use gpui_kit::{App, Bounds, WindowBounds, WindowOptions, size};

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
    let opening = gpui_kit::open_window(options, cx, build);
    cx.spawn(async move |cx| {
        if let Err(error) = opening.await {
            eprintln!("Could not open the window: {error}");
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use gpui_kit::AssetSource as _;
    use gpui_kit::assets::IconName;

    use super::*;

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
