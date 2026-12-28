use alien_backend::DisableError;

use super::*;
use crate::service::NameDraft;

const NOTHING: Answers = Answers {
    tried_off: false,
    quit_in_manual: false,
    discard: false,
};

fn stuck() -> Control {
    Control::after_disable(DisableError::StillInManualMode { fans_at_full: true })
}

/// A configuration with edits that are not saved.
fn edited() -> ConfigState {
    ConfigState::with_unsaved_profiles()
}

#[test]
fn control_is_turned_off_before_anything_is_asked() {
    let on = Control::enabled_for_test();

    assert_eq!(next_step(&on, &edited(), NOTHING), Step::TurnOff);
}

#[test]
fn manual_mode_that_would_not_go_is_warned_about_on_the_second_close() {
    let saved = ConfigState::new(true);
    let after_trying = Answers {
        tried_off: true,
        ..NOTHING
    };
    let accepted = Answers {
        quit_in_manual: true,
        ..after_trying
    };

    assert_eq!(next_step(&stuck(), &saved, NOTHING), Step::TurnOff);
    assert_eq!(next_step(&stuck(), &saved, after_trying), Step::WarnManual);
    // Unsaved edits are still asked about after that.
    assert_eq!(next_step(&stuck(), &edited(), accepted), Step::AskUnsaved);
}

#[test]
fn unsaved_edits_are_asked_about_unless_discarded() {
    let off = Control::default();
    let discard = Answers {
        discard: true,
        ..NOTHING
    };

    assert_eq!(next_step(&off, &edited(), NOTHING), Step::AskUnsaved);
    assert_eq!(next_step(&off, &edited(), discard), Step::Close);
}

#[test]
fn a_failed_save_is_said_before_closing() {
    let mut failed = edited();
    failed.set_save_problem_for_test("disk full");

    let step = next_step(&Control::default(), &failed, NOTHING);

    assert_eq!(step, Step::AskSaveFailed("disk full".to_owned()));
}

#[test]
fn changes_that_cannot_be_saved_are_not_dropped_without_asking() {
    let off = Control::default();
    let mut unusable = edited();
    unusable.set_unusable_for_test();
    let discard = Answers {
        discard: true,
        ..NOTHING
    };

    assert_eq!(
        next_step(&off, &unusable, NOTHING),
        Step::AskCannotSave(None)
    );
    assert_eq!(next_step(&off, &unusable, discard), Step::Close);
}

fn drafting(to: &str) -> ConfigState {
    let mut state = edited();
    state.set_name_draft(Some(NameDraft {
        from: "Loud".to_owned(),
        to: to.to_owned(),
    }));
    state
}

#[test]
fn a_typed_name_is_asked_about_and_applied_once() {
    let mut state = drafting("Silent");
    assert_eq!(
        next_step(&Control::default(), &state, NOTHING),
        Step::AskUnsaved
    );

    state.apply_name_draft();
    state.apply_name_draft();

    assert_eq!(state.config().profiles.default_name(), "Silent");
}

#[test]
fn a_refused_name_is_explained_instead_of_saved() {
    let step = next_step(&Control::default(), &drafting(""), NOTHING);

    assert!(matches!(step, Step::AskCannotSave(Some(_))));
}

#[test]
fn a_cleared_draft_is_not_asked_about() {
    let mut state = ConfigState::new(true);
    state.set_name_draft(Some(NameDraft {
        from: "Default".to_owned(),
        to: "Silent".to_owned(),
    }));
    assert!(state.unsaved());

    state.set_name_draft(None);

    assert!(!state.unsaved());
}
