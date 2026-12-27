use alien_core::{CurvePoint, FanRole};

use super::super::draft::Command;
use super::*;

fn fans() -> Vec<FanReading> {
    [FanRole::Cpu, FanRole::Cpu, FanRole::Gpu, FanRole::Gpu]
        .into_iter()
        .enumerate()
        .map(|(index, role)| FanReading {
            index,
            role,
            rpm: None,
            max_rpm: None,
            boost: None,
            raw_boost: None,
        })
        .collect()
}

fn give_curve(draft: &mut Draft, fan: usize, sensor: usize, boost: u8) {
    draft.select_fan(fan);
    draft.set_active(sensor, true);
    assert_eq!(draft.add(CurvePoint::new(50, boost)), Ok(()));
}

fn middle_boost(draft: &Draft) -> Option<u8> {
    Some(draft.curve()?.points().get(1)?.boost)
}

#[test]
fn the_message_names_the_fans_without_a_curve() {
    let mut draft = Draft::default();
    assert_eq!(missing_curves(&draft, &fans()), None);

    give_curve(&mut draft, 0, 0, 60);
    give_curve(&mut draft, 2, 0, 60);
    assert_eq!(
        missing_curves(&draft, &fans()).as_deref(),
        Some("CPU fan 2 and GPU fan 4 need a curve first.")
    );

    give_curve(&mut draft, 1, 0, 60);
    assert_eq!(
        missing_curves(&draft, &fans()).as_deref(),
        Some("GPU fan 4 needs a curve first.")
    );
}

#[test]
fn copying_gives_every_fan_the_same_sensors_and_undo_is_per_fan() {
    let mut draft = Draft::default();
    give_curve(&mut draft, 1, 0, 30);
    give_curve(&mut draft, 1, 1, 40);
    give_curve(&mut draft, 0, 0, 80);
    assert_eq!(draft.overwritten_by_copy(4), [1]);

    draft.copy_to_all(4);

    assert_eq!(missing_curves(&draft, &fans()), None);
    assert_eq!(draft.overwritten_by_copy(4), [0_usize; 0]);
    draft.select_fan(1);
    assert!(draft.is_active(0) && !draft.is_active(1));
    assert_eq!(middle_boost(&draft), Some(80));
    assert_eq!(draft.run(Command::Undo), Ok(()));
    assert_eq!(middle_boost(&draft), Some(30));
    draft.set_active(1, true);
    assert_eq!(middle_boost(&draft), Some(40));
    draft.select_fan(2);
    assert_eq!(middle_boost(&draft), Some(80));
}
