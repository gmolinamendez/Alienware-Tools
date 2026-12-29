//! What a helper process is told, and what it may then write.

use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

#[derive(Default)]
pub(super) struct Told(Mutex<Vec<(&'static str, Option<ManualHold>)>>, AtomicUsize);

impl Told {
    pub(super) fn said(&self) -> Vec<(&'static str, Option<ManualHold>)> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn push(&self, what: &'static str, hold: Option<&ManualHold>) {
        let mut said = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        said.push((what, hold.cloned()));
    }

    pub(super) fn last(&self) -> Option<&'static str> {
        self.said().last().map(|&(what, _)| what)
    }
}

impl ManualWatch for Told {
    fn holding(&self, hold: &ManualHold) {
        self.push("holding", Some(hold));
    }

    fn waiting(&self, hold: &ManualHold) {
        self.push("waiting", Some(hold));
    }

    fn released(&self) {
        self.push("released", None);
    }

    fn working(&self) {
        self.1.fetch_add(1, Ordering::SeqCst);
    }
}

/// What a session in manual mode, come from `a1`, would have told a helper.
fn hold() -> ManualHold {
    ManualHold {
        previous: 0xa1,
        return_mode: Some(0xa1),
        codes: [(2, 0xa1)].into(),
    }
}

#[test]
fn it_is_told_before_manual_mode_is_set_and_when_it_is_left() -> TestResult {
    let rig = rig(|_| {});
    let told = Arc::new(Told::default());
    rig.control.watch(told.clone());
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 2)?;
    assert!(told.said().is_empty());

    rig.control.set_manual_mode(&permit)?;

    let from_a0 = ManualHold {
        previous: 0xa0,
        ..hold()
    };
    assert_eq!(told.said(), [("holding", Some(from_a0))]);
    rig.control.disable(false)?;
    assert_eq!(told.last(), Some("released"));
    Ok(())
}

#[test]
fn a_manual_mode_that_cannot_be_left_waits_for_the_user() -> TestResult {
    let rig = rig(|_| {});
    let told = Arc::new(Told::default());
    rig.control.watch(told.clone());
    rig.in_manual_mode()?;
    rig.machine().refuses_power = true;
    let runs = told.1.load(Ordering::SeqCst);

    assert!(rig.control.disable(true).is_err());

    // Heard before each run, not only at the start of the restore.
    assert!(told.1.load(Ordering::SeqCst) >= runs + 4);
    assert_eq!(told.last(), Some("waiting"));
    Ok(())
}

#[test]
fn it_leaves_a_manual_mode_another_process_set() {
    let rig = rig(|machine| {
        machine.mode = 0;
        machine.boost = [20, 20];
    });

    let given = rig.control.give_back(&hold(), true);

    assert!(matches!(given, GivenBack::Restored(Ok(_))), "{given:?}");
    assert_eq!(rig.machine().mode, 0xa1);
    assert_eq!(rig.machine().boost, [0, 0]);
}

#[test]
fn it_writes_nothing_unless_the_mode_is_manual_now() {
    for present in [0xa0, G_MODE] {
        let rig = rig(|machine| machine.mode = present);

        let given = rig.control.give_back(&hold(), true);

        assert_eq!(given, GivenBack::NotManual);
        assert!(rig.writes().is_empty());
    }
    let unreadable = rig(|machine| machine.blind = 100);
    assert_eq!(
        unreadable.control.give_back(&hold(), true),
        GivenBack::Unreadable
    );
    assert!(unreadable.writes().is_empty());
}

#[test]
fn without_a_usable_way_back_the_fans_are_held_full() {
    let rig = rig(|machine| machine.mode = 0);
    let nonsense = ManualHold {
        previous: 0,
        return_mode: Some(G_MODE),
        codes: [(0, 0xa0), (9, 0xa1), (1, G_MODE)].into(),
    };

    let given = rig.control.give_back(&nonsense, true);

    let stuck = DisableError::StillInManualMode { fans_at_full: true };
    assert_eq!(given, GivenBack::Restored(Err(stuck)));
    assert_eq!(rig.writes(), ["setfans=100,100"]);
}
