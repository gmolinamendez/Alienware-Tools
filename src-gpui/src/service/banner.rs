//! The banner for what the service has to say. The window shows it above every
//! page.

use alien_store::{FolderError, LoadError};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App};

use super::config::ConfigState;
use super::control::messages;
use super::{Request, send, state};
use crate::components::banner::{BannerKind, banner as strip};
use crate::components::button::secondary_button;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    KeepOld,
    Retry,
    /// Turn control off again: the retry after a failed disable.
    TurnOff,
    Dismiss,
    DismissKept,
}

/// What the banner says and offers. `None` when there is nothing to say.
pub(super) fn contents(config: &ConfigState) -> Option<(String, Option<Action>)> {
    let Some(problem) = config.load_problem() else {
        if let Some(problem) = config.save_problem() {
            let retry = config.has_store().then_some(Action::Retry);
            return Some((problem.to_owned(), retry));
        }
        let kept = config.kept_file()?;
        let told = format!("Your old settings file is kept as {kept}.");
        return Some((told, Some(Action::DismissKept)));
    };
    // Set if keeping the old file was asked for and did not work.
    let failed = config.save_problem().filter(|_| config.has_store());
    let message = failed.map_or_else(|| not_loaded(problem), str::to_owned);
    Some((message, config.can_keep_old().then_some(Action::KeepOld)))
}

/// Short, because the banner is one line: no paths and no parser detail.
fn not_loaded(problem: &LoadError) -> String {
    let reason = match problem {
        LoadError::Folder(FolderError::Link(_)) => "the app's data folder is a link or junction",
        LoadError::Folder(FolderError::Io(_)) => "the app's data folder could not be opened",
        LoadError::Read(_) => "the file could not be read",
        LoadError::TooLarge => "the file is too large",
        LoadError::Damaged(_) => "the file is damaged",
        LoadError::UnknownVersion(_) => "the file is from another version of the app",
    };
    format!("Settings were not loaded: {reason}. Nothing was changed.")
}

/// Whether the window is showing the service banner. A page then shows none of
/// its own, so that there is one at a time.
pub fn has_banner(cx: &App) -> bool {
    contents(state(cx).read(cx).config()).is_some()
}

pub fn banner(cx: &App) -> Option<AnyElement> {
    let service = state(cx);
    let service = service.read(cx);
    // What may leave the fans low outranks what concerns the settings.
    let problem = |(message, action)| (BannerKind::Error, message, action);
    let settings = |(message, action)| {
        let kind = match action {
            Some(Action::DismissKept) => BannerKind::Info,
            _ => BannerKind::Error,
        };
        (kind, message, action)
    };
    let closing = || {
        let notice = service.closing_notice()?.to_owned();
        Some((BannerKind::Info, notice, None))
    };
    let (kind, message, action) = messages::contents(service.control())
        .map(problem)
        .or_else(closing)
        .or_else(|| contents(service.config()).map(settings))?;
    let button = action.map(|action| {
        let (id, label) = match action {
            Action::KeepOld => ("keep-old-settings", "Start new settings (old file is kept)"),
            Action::Retry => ("retry-save", "Try again"),
            Action::TurnOff => ("retry-disable", "Try again"),
            Action::Dismiss => ("dismiss-message", "Dismiss"),
            Action::DismissKept => ("dismiss-kept-file", "Dismiss"),
        };
        secondary_button(id, label, cx)
            .on_click(move |_, _, cx| {
                let request = match action {
                    Action::KeepOld => Request::KeepOldAndStartNew,
                    Action::Retry => Request::RetrySave,
                    Action::TurnOff => Request::DisableControl,
                    Action::Dismiss => Request::DismissControlMessage,
                    Action::DismissKept => Request::DismissKeptFile,
                };
                send(request, cx);
            })
            .into_any_element()
    });
    Some(strip(kind, message, button, cx).into_any_element())
}
