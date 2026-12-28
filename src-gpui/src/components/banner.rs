use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, SharedString, div};

use crate::app::ShowSettings;
use crate::components::button::secondary_button;
use crate::theme::{self, size::*};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BannerKind {
    Info,
    ControlEnabled,
    Error,
}

/// The one line a page shows while nothing is read, with the way to change that.
pub fn monitoring_off(cx: &App) -> AnyElement {
    let open = secondary_button("open-settings", "Open Settings", cx)
        .on_click(|_, window, cx| window.dispatch_action(Box::new(ShowSettings), cx))
        .into_any_element();
    let message = "Monitoring is off, so nothing is read or changed.";
    banner(BannerKind::Info, message, Some(open), cx).into_any_element()
}

/// Full-width strip under the tab bar. A long message wraps and the strip
/// grows; `action` sits on the right and always stays in sight.
pub fn banner(
    kind: BannerKind,
    message: impl Into<SharedString>,
    action: Option<AnyElement>,
    cx: &App,
) -> impl IntoElement {
    let tokens = theme::tokens(cx);
    let theme = cx.theme();
    let (icon, background, color) = match kind {
        BannerKind::Info => (IconName::Info, theme.muted, theme.foreground),
        BannerKind::ControlEnabled => (IconName::LockOpen, tokens.write_bg, tokens.write_fg),
        BannerKind::Error => (IconName::TriangleAlert, tokens.danger_bg, theme.danger),
    };
    div()
        .w_full()
        // Grows when the message needs a second line.
        .min_h(BANNER_HEIGHT)
        .flex_none()
        .px(SPACE_4)
        .py(SPACE_1)
        .flex()
        .items_center()
        .gap(SPACE_2)
        .bg(background)
        .text_color(color)
        .child(Icon::new(icon))
        .child(div().flex_1().min_w_0().child(message.into()))
        .children(action.map(|action| div().flex_none().child(action)))
}
