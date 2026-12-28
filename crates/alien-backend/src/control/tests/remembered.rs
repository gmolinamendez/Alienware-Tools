//! Power modes kept from an earlier run. The stand-in machine's states are
//! manual, `a0` and `a1`, and it starts in `a0`.

use std::collections::BTreeMap;

use alien_core::{Machine as Identity, RememberedModes};

use super::super::restore::ModeSource;
use super::*;

/// What the rig's computer calls itself.
fn this_computer() -> Identity {
    Identity {
        model: "Test model".to_owned(),
        bios: "1.0".to_owned(),
    }
}

fn saved(codes: &[(usize, u8)]) -> Option<RememberedModes> {
    let codes = codes.iter().copied();
    Some(RememberedModes::new(this_computer(), MODES.len(), codes))
}

fn codes(entries: &[(usize, u8)]) -> BTreeMap<usize, u8> {
    entries.iter().copied().collect()
}

/// What a BIOS update that reordered the states would leave behind.
const SWAPPED: [(usize, u8); 2] = [(1, 0xa1), (2, 0xa0)];

#[test]
fn a_saved_mode_in_the_present_reading_is_a_way_back_at_once() -> TestResult {
    let rig = rig(|_| {});
    rig.control.recall(saved(&[(1, 0xa0), (2, 0xa1)]));
    assert_eq!(rig.control.known_state().remembered, None);

    let (permit, _) = rig.control.enable(false)?;

    assert!(rig.writes().is_empty());
    assert_eq!(rig.control.known_state().return_mode, Some(0xa0));
    rig.control.set_manual_mode(&permit)?;
    let report = rig.control.disable(true)?;
    assert_eq!(report.applied_mode, Some((0xa0, ModeSource::Previous)));
    assert_eq!(rig.machine().mode, 0xa0);
    Ok(())
}

#[test]
fn what_another_machine_saved_is_not_used() -> TestResult {
    let entries = [(1, 0xa0)];
    let other_bios = Identity {
        bios: "1.1".to_owned(),
        ..this_computer()
    };
    let other_model = Identity {
        model: "Another model".to_owned(),
        ..this_computer()
    };
    for stale in [
        RememberedModes::new(other_bios, MODES.len(), entries),
        RememberedModes::new(other_model, MODES.len(), entries),
        RememberedModes::new(this_computer(), MODES.len() + 1, entries),
    ] {
        let rig = rig(|_| {});
        rig.control.recall(Some(stale));

        rig.control.enable(false)?;

        let known = rig.control.known_state();
        assert_eq!((known.return_mode, known.codes), (None, codes(&[])));
    }
    Ok(())
}

#[test]
fn manual_g_mode_or_an_unknown_reading_is_no_way_back() -> TestResult {
    for present in [0, G_MODE, 0xa1] {
        let rig = rig(|machine| machine.mode = present);
        rig.control.recall(saved(&[(1, 0xa0)]));

        rig.control.enable(false)?;

        assert_eq!(rig.control.known_state().return_mode, None, "{present:#x}");
    }
    Ok(())
}

#[test]
fn a_confirmed_write_replaces_what_was_saved_for_its_index() -> TestResult {
    let rig = rig(|_| {});
    rig.control.recall(saved(&[(1, 0x77)]));
    let (permit, _) = rig.control.enable(false)?;

    rig.control.set_power_mode(&permit, 1)?;

    let known = rig.control.known_state();
    assert_eq!(known.codes, codes(&[(1, 0xa0)]));
    let kept = known.remembered.ok_or("nothing to save")?;
    assert_eq!(kept.codes(), &codes(&[(1, 0xa0)]));
    Ok(())
}

#[test]
fn a_restore_that_lands_in_another_mode_drops_the_entry() -> TestResult {
    let rig = rig(|_| {});
    rig.control.recall(saved(&SWAPPED));
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_manual_mode(&permit)?;

    let disabled = rig.control.disable(true);

    assert!(disabled.is_err());
    let known = rig.control.known_state();
    assert_eq!(known.codes, codes(&[(1, 0xa1)]));
    assert_eq!(known.return_mode, None);
    Ok(())
}

#[test]
fn a_write_that_did_not_land_keeps_the_way_out_of_manual_mode() -> TestResult {
    let rig = rig(|_| {});
    rig.control.recall(saved(&[(1, 0xa0)]));
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_manual_mode(&permit)?;
    rig.machine().refuses_power = true;

    assert!(rig.control.disable(true).is_err());
    assert_eq!(rig.control.known_state().codes, codes(&[(1, 0xa0)]));

    rig.machine().refuses_power = false;
    rig.control.disable(true)?;
    assert_eq!(rig.machine().mode, 0xa0);
    Ok(())
}

#[test]
fn an_urgent_restore_claims_a_mode_only_when_it_reads_back() -> TestResult {
    let right = [(1, 0xa0), (2, 0xa1)];
    for (entries, claimed) in [(right, Some((0xa0, ModeSource::Previous))), (SWAPPED, None)] {
        let rig = rig(|_| {});
        rig.control.recall(saved(&entries));
        let (permit, _) = rig.control.enable(false)?;
        rig.control.set_manual_mode(&permit)?;

        let report = rig.control.restore_urgently(rig.control.revoke(), false)?;

        assert_eq!(report.applied_mode, claimed);
        let still_known = rig.control.known_state().codes.values().any(|&c| c == 0xa0);
        assert_eq!(still_known, claimed.is_some());
    }
    Ok(())
}

/// The sleep is near, so the way out is written at once. Its mode is then not
/// read, which says nothing about where the index leads.
#[test]
fn a_hurried_write_that_is_not_read_back_forgets_nothing() -> TestResult {
    let right = [(1, 0xa0), (2, 0xa1)];
    let rig = rig(|_| {});
    rig.control.recall(saved(&right));
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_manual_mode(&permit)?;
    rig.control.sleep_is_coming();
    {
        let mut machine = rig.machine();
        machine.launches.clear();
        machine.blind = 1;
    }

    rig.control.restore_urgently(rig.control.revoke(), false)?;

    let first = rig.machine().launches.first().cloned();
    assert_eq!(first.as_deref(), Some("setpower=1"));
    assert_eq!(rig.control.known_state().codes, codes(&right));
    Ok(())
}

/// A sleep during a start: the switch to manual mode may not have landed, so a
/// refused `setpower` leaves the mode from before, which is no sign that the
/// index leads there.
#[test]
fn a_hurried_write_over_an_unread_mode_forgets_nothing() -> TestResult {
    let right = [(1, 0xa0), (2, 0xa1)];
    let rig = rig(|_| {});
    rig.control.recall(saved(&right));
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 2)?;
    rig.control.sleep_is_coming();
    rig.machine().refuses_power = true;

    let _ = rig.control.restore_urgently(rig.control.revoke(), true);

    assert_eq!(rig.control.known_state().codes, codes(&right));
    Ok(())
}
