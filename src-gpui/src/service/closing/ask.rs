//! The questions closing can ask. Focus starts on the choice that loses
//! nothing, and Enter on the dialog itself does nothing.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, WindowExt as _};
use gpui_kit::prelude::*;
use gpui_kit::{App, SharedString, Window, div};

use super::{Answers, Service};
use crate::components::button::secondary_button;
use crate::service::{Request, send, state};
use crate::theme::size::*;

#[derive(Debug, Clone, Copy)]
enum Choice {
    Stay,
    QuitInManual,
    Save,
    Retry,
    Discard,
}

struct Question {
    title: &'static str,
    detail: SharedString,
    /// The last is the one that goes ahead.
    choices: &'static [(Choice, &'static str)],
    destructive: bool,
}

pub(super) fn quit_in_manual_mode(window: &mut Window, cx: &mut App) {
    let question = Question {
        title: "Quit while manual fan mode may still be on?",
        detail: "A normal power mode could not be confirmed. Nothing watches the fans once the \
                 app has quit. If the fans stay loud, restart the computer."
            .into(),
        choices: &[
            (Choice::Stay, "Cancel"),
            (Choice::QuitInManual, "Quit anyway"),
        ],
        destructive: true,
    };
    show(question, window, cx);
}

pub(super) fn unsaved(window: &mut Window, cx: &mut App) {
    let question = Question {
        title: "Save your changes before closing?",
        detail: "Profiles have changes that are not saved.".into(),
        choices: &[
            (Choice::Stay, "Cancel"),
            (Choice::Discard, "Discard changes"),
            (Choice::Save, "Save"),
        ],
        destructive: false,
    };
    show(question, window, cx);
}

pub(super) fn save_failed(problem: String, window: &mut Window, cx: &mut App) {
    let question = Question {
        title: "Your changes could not be saved",
        detail: problem.into(),
        choices: &[
            (Choice::Stay, "Cancel"),
            (Choice::Discard, "Quit without saving"),
            (Choice::Retry, "Try again"),
        ],
        destructive: false,
    };
    show(question, window, cx);
}

/// Trying again cannot help here: the banner offers what can.
pub(super) fn cannot_save(refused_name: Option<String>, window: &mut Window, cx: &mut App) {
    let detail = match refused_name {
        Some(reason) => format!(
            "The typed profile name cannot be used: {reason}. To keep your changes, cancel and \
             change the name on Profiles."
        )
        .into(),
        None => "The settings file cannot be used. To keep them, cancel and see the message at \
                 the top of the window."
            .into(),
    };
    let question = Question {
        title: "Your changes cannot be saved",
        detail,
        choices: &[
            (Choice::Stay, "Cancel"),
            (Choice::Discard, "Quit without saving"),
        ],
        destructive: true,
    };
    show(question, window, cx);
}

fn show(question: Question, window: &mut Window, cx: &mut App) {
    let Question {
        title,
        detail,
        choices,
        destructive,
    } = question;
    let safe_focus = cx.focus_handle().tab_stop(true);
    let focus = safe_focus.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let buttons = choices.iter().enumerate().map(|(place, &(choice, label))| {
            let goes_ahead = place + 1 == choices.len();
            let button = if goes_ahead {
                let button = Button::new(label).label(label).large().h(CONTROL_HEIGHT);
                if destructive {
                    button.danger()
                } else {
                    button.primary()
                }
            } else {
                let button = secondary_button(label, label, cx);
                match choice {
                    Choice::Stay => button.track_focus(&safe_focus),
                    _ => button,
                }
            };
            button.on_click(move |_, window, cx| {
                window.close_dialog(cx);
                answer(choice, cx);
            })
        });
        dialog
            .w(DIALOG_WIDTH)
            .bg(cx.theme().popover)
            .title(title)
            .on_ok(|_, _, _| false)
            // Esc, a click beside the dialog and its cross: all cancel.
            .on_cancel(|_, _, cx| {
                answer(Choice::Stay, cx);
                true
            })
            .child(div().child(detail.clone()))
            .footer(DialogFooter::new().children(buttons))
    });
    window.defer(cx, move |window, cx| focus.focus(window, cx));
}

fn answer(choice: Choice, cx: &mut App) {
    state(cx).update(cx, |service, _| service.closing.asking = false);
    let set = |change: fn(&mut Answers), cx: &mut App| {
        state(cx).update(cx, |service: &mut Service, cx| {
            change(&mut service.closing.answers);
            service.continue_closing(cx);
        });
    };
    match choice {
        Choice::Stay => state(cx).update(cx, |service, _| service.stay_open()),
        Choice::QuitInManual => set(|answers| answers.quit_in_manual = true, cx),
        Choice::Discard => set(|answers| answers.discard = true, cx),
        Choice::Save => save(Request::SaveConfig, cx),
        Choice::Retry => save(Request::RetrySave, cx),
    }
}

/// A name still in its field is part of what the user wants saved.
fn save(request: Request, cx: &mut App) {
    state(cx).update(cx, |service, cx| {
        service.config.apply_name_draft();
        cx.notify();
    });
    send(request, cx);
}
