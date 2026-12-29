//! Closing the window: never while this app controls the fans, and never
//! dropping edits without asking. [`next_step`] decides, [`ask`] shows the
//! questions.

mod ask;

use gpui_kit::{AnyWindowHandle, App, AppContext as _, Context, Window};

use super::control::{Control, Operation, Phase};
use super::{ConfigState, Service};

/// What has happened since the user first asked to close.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct Answers {
    /// Turning control off has been tried for this close.
    pub(super) tried_off: bool,
    pub(super) quit_in_manual: bool,
    pub(super) discard: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Step {
    Close,
    /// Turning control off is on its way.
    Wait,
    TurnOff,
    WarnManual,
    AskUnsaved,
    AskSaveFailed(String),
    /// There are changes that cannot be saved: the file they belong in cannot
    /// be used, or, with a reason here, a typed profile name is refused.
    AskCannotSave(Option<String>),
}

#[derive(Default)]
pub(super) struct Closing {
    /// The window that asked to close and is being held open.
    window: Option<AnyWindowHandle>,
    pub(super) answers: Answers,
    /// Held open until turning control off has ended.
    pub(super) turning_off: bool,
    /// A question is on screen, so no second one is opened over it.
    asking: bool,
}

pub(super) fn next_step(control: &Control, config: &ConfigState, answers: Answers) -> Step {
    if control.in_flight() {
        return Step::Wait;
    }
    if matches!(
        control.phase(),
        Phase::On | Phase::Starting | Phase::Stopping
    ) {
        return Step::TurnOff;
    }
    if control.may_be_manual() && !answers.quit_in_manual {
        return if answers.tried_off {
            Step::WarnManual
        } else {
            Step::TurnOff
        };
    }
    if answers.discard {
        return Step::Close;
    }
    let unusable = config.has_store() && config.load_problem().is_some();
    if unusable && config.unsaved_at_all() {
        return Step::AskCannotSave(None);
    }
    if let Some(reason) = config.refused_name().filter(|_| config.can_save()) {
        return Step::AskCannotSave(Some(reason));
    }
    match config.save_problem() {
        Some(problem) if config.has_store() && config.unsaved_at_all() => {
            Step::AskSaveFailed(problem.to_owned())
        }
        _ if config.unsaved() && config.can_save() => Step::AskUnsaved,
        _ => Step::Close,
    }
}

/// Exit from the icon next to the clock: the same questions and the same way
/// back as closing the window.
pub(crate) fn close_for_real(window: &mut Window, cx: &mut App) {
    let service = crate::service::state(cx);
    if service.update(cx, |service, cx| service.should_close(window, cx)) {
        window.remove_window();
    }
}

impl Service {
    /// The answer to the window asking whether it may close.
    pub(super) fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let handle = window.window_handle();
        self.closing.window = Some(handle);
        match next_step(&self.control, &self.config, self.closing.answers) {
            Step::Close => true,
            step => {
                // A dialog cannot be opened while the window is being asked.
                cx.defer(move |cx| {
                    let _ = cx.update_window(handle, |_, window, cx| {
                        let service = crate::service::state(cx);
                        service.update(cx, |service, cx| service.take_step(step, window, cx));
                    });
                });
                false
            }
        }
    }

    fn take_step(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        let asks = matches!(
            step,
            Step::WarnManual | Step::AskUnsaved | Step::AskSaveFailed(_) | Step::AskCannotSave(_)
        );
        if asks && std::mem::replace(&mut self.closing.asking, true) {
            return;
        }
        match step {
            Step::Close => window.remove_window(),
            Step::Wait => {
                // A disable already on its way counts as this close's own: if
                // it fails, the window stays open to say so.
                if self.control.phase() == Phase::Stopping {
                    self.closing.answers.tried_off = true;
                    self.closing.turning_off = true;
                }
                cx.notify();
            }
            Step::TurnOff => {
                self.closing.answers.tried_off = true;
                self.closing.turning_off = true;
                self.push(Operation::Disable, cx);
            }
            Step::WarnManual => ask::quit_in_manual_mode(window, cx),
            Step::AskUnsaved => ask::unsaved(window, cx),
            Step::AskSaveFailed(problem) => ask::save_failed(problem, window, cx),
            Step::AskCannotSave(name) => ask::cannot_save(name, window, cx),
        }
    }

    /// Whether a close has been asked for and is being worked through.
    pub(crate) fn is_closing(&self) -> bool {
        self.closing.window.is_some()
    }

    /// What to say while a close waits for control to end.
    pub(super) fn closing_notice(&self) -> Option<&'static str> {
        let waiting = self.closing.window.is_some() && self.control.phase() == Phase::Stopping;
        waiting.then_some("Turning cooling control off before closing.")
    }

    /// Goes on with a close that was waiting for control or for a save.
    pub(super) fn continue_closing(&mut self, cx: &mut Context<Self>) {
        let Some(handle) = self.closing.window else {
            return;
        };
        if self.control.in_flight() || self.config.saving() {
            return;
        }
        // A disable that failed keeps the window open with the message. The
        // user closes again to go on.
        let turned_off = std::mem::take(&mut self.closing.turning_off);
        if turned_off && matches!(self.control.disable_result(), Some(Err(_))) {
            self.closing.window = None;
            return;
        }
        let step = next_step(&self.control, &self.config, self.closing.answers);
        cx.defer(move |cx| {
            let _ = cx.update_window(handle, |_, window, cx| {
                let service = crate::service::state(cx);
                service.update(cx, |service, cx| service.take_step(step, window, cx));
            });
        });
    }

    /// The user chose to stay: the next close asks from the start.
    pub(super) fn stay_open(&mut self) {
        let tried_off = self.closing.answers.tried_off;
        self.closing = Closing::default();
        self.closing.answers.tried_off = tried_off;
    }
}

#[cfg(test)]
mod tests;
