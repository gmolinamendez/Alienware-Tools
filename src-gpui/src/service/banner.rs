//! The banner for what the service has to say. The window shows it above every
//! page.

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App};

use super::{Request, send, state};
use crate::components::banner::{BannerKind, banner as strip};
use crate::components::button::secondary_button;

pub fn banner(cx: &App) -> Option<AnyElement> {
    let service = state(cx);
    let config = service.read(cx).config();
    if let Some(problem) = config.load_problem() {
        let message = format!("Settings were not loaded: {problem}. The file was left as it is.");
        let action = secondary_button("keep-old-settings", "Keep it and start new", cx)
            .on_click(|_, _, cx| send(Request::KeepOldAndStartNew, cx));
        return Some(
            strip(
                BannerKind::Error,
                message,
                Some(action.into_any_element()),
                cx,
            )
            .into_any_element(),
        );
    }
    let problem = config.save_problem()?.to_owned();
    let retry = secondary_button("retry-save", "Try again", cx)
        .on_click(|_, _, cx| send(Request::SaveConfig, cx));
    Some(
        strip(
            BannerKind::Error,
            problem,
            Some(retry.into_any_element()),
            cx,
        )
        .into_any_element(),
    )
}
