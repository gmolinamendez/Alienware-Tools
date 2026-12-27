//! The banner for what the service has to say. The window shows it above every
//! page.

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App};

use super::config::{ConfigState, describe};
use super::{Request, send, state};
use crate::components::banner::{BannerKind, banner as strip};
use crate::components::button::secondary_button;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    KeepOld,
    Retry,
}

/// What the banner says and offers. `None` when there is nothing to say.
pub(super) fn contents(config: &ConfigState) -> Option<(String, Option<Action>)> {
    let Some(problem) = config.load_problem() else {
        let problem = config.save_problem()?.to_owned();
        return Some((problem, config.has_store().then_some(Action::Retry)));
    };
    let problem = describe(&**problem);
    let mut message = format!("Settings were not loaded: {problem}. Nothing was changed.");
    // Set if keeping the old file was asked for and did not work.
    if let Some(failed) = config.save_problem().filter(|_| config.has_store()) {
        message = format!("{failed}. {message}");
    }
    Some((message, config.can_keep_old().then_some(Action::KeepOld)))
}

pub fn banner(cx: &App) -> Option<AnyElement> {
    let service = state(cx);
    let (message, action) = contents(service.read(cx).config())?;
    let button = action.map(|action| {
        let (id, label) = match action {
            Action::KeepOld => ("keep-old-settings", "Keep it and start new"),
            Action::Retry => ("retry-save", "Try again"),
        };
        secondary_button(id, label, cx)
            .on_click(move |_, _, cx| {
                let request = match action {
                    Action::KeepOld => Request::KeepOldAndStartNew,
                    Action::Retry => Request::SaveConfig,
                };
                send(request, cx);
            })
            .into_any_element()
    });
    Some(strip(BannerKind::Error, message, button, cx).into_any_element())
}
