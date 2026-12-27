//! The banner for what the service has to say. The window shows it above every
//! page.

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App};

use super::config::describe;
use super::{Request, send, state};
use crate::components::banner::{BannerKind, banner as strip};
use crate::components::button::secondary_button;

pub fn banner(cx: &App) -> Option<AnyElement> {
    let service = state(cx);
    let config = service.read(cx).config();
    if let Some(problem) = config.load_problem() {
        let problem = describe(&**problem);
        let message = format!("Settings were not loaded: {problem}. Nothing was changed.");
        let action = config.can_keep_old().then(|| {
            secondary_button("keep-old-settings", "Keep it and start new", cx)
                .on_click(|_, _, cx| send(Request::KeepOldAndStartNew, cx))
                .into_any_element()
        });
        return Some(strip(BannerKind::Error, message, action, cx).into_any_element());
    }
    let problem = config.save_problem()?.to_owned();
    let retry = secondary_button("retry-save", "Try again", cx)
        .on_click(|_, _, cx| send(Request::SaveConfig, cx))
        .into_any_element();
    Some(strip(BannerKind::Error, problem, Some(retry), cx).into_any_element())
}
