//! The decision alone: no clock, thread or program.

mod limits;

use std::time::Duration;

use alien_core::{
    Celsius, FanCurve, FanReading, FanRole, PowerMode, TemperatureReading, ThermalSnapshot,
};

use super::boosts;
use crate::control::fan_loop::step::{Decision, LoopState};
use crate::control::{FanPlan, LoopExit, SensorCurve};

/// Boost equals temperature.
fn follow(sensor: usize) -> SensorCurve {
    SensorCurve {
        sensor,
        curve: FanCurve::default(),
    }
}

/// The first fan follows sensor 0, the second both sensors.
fn plan() -> Option<FanPlan> {
    FanPlan::new(vec![vec![follow(0)], vec![follow(0), follow(1)]])
}

struct Bench {
    plan: FanPlan,
    state: LoopState,
    /// What the fans report, which follows every confirmed write.
    shown: [u32; 2],
}

fn bench() -> Result<Bench, &'static str> {
    Ok(Bench {
        plan: plan().ok_or("plan")?,
        state: LoopState::new(Duration::from_secs(60)),
        shown: [0, 0],
    })
}

impl Bench {
    fn snapshot(&self, temperatures: &[f32]) -> ThermalSnapshot {
        let fans = self
            .shown
            .iter()
            .enumerate()
            .map(|(index, &boost)| FanReading {
                index,
                role: FanRole::Other,
                rpm: None,
                max_rpm: None,
                boost: Some(boost),
                raw_boost: Some(boost),
            });
        let temperatures = temperatures.iter().enumerate();
        let temperatures = temperatures.map(|(position, &degrees)| TemperatureReading {
            name: format!("Sensor {position}"),
            temperature: Celsius::new(degrees).ok(),
        });
        ThermalSnapshot {
            fans: fans.collect(),
            temperatures: temperatures.collect(),
            power_mode: Some(PowerMode {
                name: String::new(),
                raw: PowerMode::MANUAL_RAW,
            }),
            g_mode: Some(false),
            tcc: None,
            xmp_profile: None,
        }
    }

    /// One step whose write, if any, takes.
    fn read(&mut self, snapshot: Option<ThermalSnapshot>) -> Decision {
        let decision = self
            .state
            .step(&self.plan, snapshot.as_ref(), Duration::ZERO);
        if let Decision::Write(written) = &decision {
            for (shown, boost) in self.shown.iter_mut().zip(written) {
                *shown = u32::from(boost.get());
            }
            self.state.record_write(true);
        }
        decision
    }

    fn step(&mut self, temperatures: [f32; 2]) -> Decision {
        let snapshot = self.snapshot(&temperatures);
        self.read(Some(snapshot))
    }
}

fn write(values: [u8; 2]) -> Decision {
    Decision::Write(boosts(values))
}

type TestResult = Result<(), &'static str>;

#[test]
fn each_fan_takes_its_hottest_sensor_rounded_up() -> TestResult {
    let mut bench = bench()?;

    assert_eq!(bench.step([40.2, 60.0]), write([41, 60]));
    Ok(())
}

#[test]
fn fans_rise_at_once_and_fall_after_three_cooler_readings() -> TestResult {
    let mut bench = bench()?;

    assert_eq!(bench.step([50.0, 50.0]), write([50, 50]));
    assert_eq!(bench.step([70.0, 70.0]), write([70, 70]));
    assert_eq!(bench.step([40.0, 40.0]), Decision::Keep);
    assert_eq!(bench.step([40.0, 40.0]), Decision::Keep);
    assert_eq!(bench.step([40.0, 40.0]), write([40, 40]));
    Ok(())
}

#[test]
fn writes_again_when_the_fans_no_longer_show_the_value() -> TestResult {
    let mut bench = bench()?;
    bench.step([50.0, 50.0]);

    // The tool may report one less.
    bench.shown = [49, 49];
    assert_eq!(bench.step([50.0, 50.0]), Decision::Keep);
    bench.shown = [0, 0];
    assert_eq!(bench.step([50.0, 50.0]), write([50, 50]));
    Ok(())
}

#[test]
fn a_change_of_one_point_is_written() -> TestResult {
    let mut bench = bench()?;
    bench.step([50.0, 50.0]);

    assert_eq!(bench.step([51.0, 51.0]), write([51, 51]));
    Ok(())
}

#[test]
fn an_unread_sensor_with_no_history_means_full_for_its_fans() -> TestResult {
    let mut bench = bench()?;

    // Only the second fan follows the unread sensor.
    assert_eq!(bench.step([40.0, 0.0]), write([40, 100]));
    Ok(())
}

#[test]
fn a_dead_sensor_that_drives_no_fan_is_ignored() -> TestResult {
    let mut bench = bench()?;
    bench.plan = FanPlan::new(vec![vec![follow(0)], vec![follow(0)]]).ok_or("plan")?;

    assert_eq!(bench.step([40.0, 0.0]), write([40, 40]));
    for _ in 0..3 {
        assert_eq!(bench.step([40.0, 0.0]), Decision::Keep);
    }
    Ok(())
}

#[test]
fn a_failed_first_reading_sends_the_fans_to_full() -> TestResult {
    let mut bench = bench()?;

    assert_eq!(bench.read(None), write([100, 100]));
    assert_eq!(bench.read(None), Decision::Keep);
    Ok(())
}

#[test]
fn the_limit_holds_while_the_mode_is_unreadable() -> TestResult {
    let mut bench = bench()?;
    bench.step([50.0, 50.0]);
    let mut snapshot = bench.snapshot(&[95.0, 50.0]);
    snapshot.power_mode = None;

    assert_eq!(bench.read(Some(snapshot)), write([100, 100]));
    Ok(())
}

#[test]
fn an_unreadable_mode_never_lowers_a_fan() -> TestResult {
    let mut bench = bench()?;
    bench.step([80.0, 80.0]);
    bench.step([40.0, 40.0]);
    bench.step([40.0, 40.0]);
    let mut snapshot = bench.snapshot(&[40.0, 40.0]);
    snapshot.power_mode = None;

    assert_eq!(bench.read(Some(snapshot)), Decision::Keep);
    Ok(())
}

#[test]
fn an_unread_sensor_never_lowers_a_fan() -> TestResult {
    let mut bench = bench()?;
    bench.step([80.0, 80.0]);
    bench.step([40.0, 40.0]);
    bench.step([40.0, 40.0]);

    // A zero is a failed read, not a cold sensor. Only the second fan follows
    // that sensor, so only it is held.
    assert_eq!(bench.step([40.0, 0.0]), write([40, 80]));
    Ok(())
}

#[test]
fn three_missed_readings_in_a_row_leave_manual_mode() -> TestResult {
    let mut bench = bench()?;
    let leave = Decision::Leave(LoopExit::ReadFailed);
    bench.step([50.0, 50.0]);
    let mut no_mode = bench.snapshot(&[50.0, 50.0]);
    no_mode.power_mode = None;

    assert_eq!(bench.read(None), Decision::Keep);
    assert_eq!(bench.read(None), Decision::Keep);
    assert_eq!(bench.step([50.0, 50.0]), Decision::Keep);
    assert_eq!(bench.read(None), Decision::Keep);
    assert_eq!(bench.read(Some(no_mode)), Decision::Keep);
    assert_eq!(bench.step([50.0, 0.0]), leave);
    Ok(())
}

#[test]
fn a_needed_sensor_never_read_ends_the_loop_on_the_third_step() -> TestResult {
    let mut bench = bench()?;

    assert_eq!(bench.step([50.0, 0.0]), write([50, 100]));
    bench.step([50.0, 0.0]);
    assert_eq!(
        bench.step([50.0, 0.0]),
        Decision::Leave(LoopExit::ReadFailed)
    );
    Ok(())
}

#[test]
fn any_sensor_at_the_limit_sends_every_fan_to_full() -> TestResult {
    let plan = FanPlan::new(vec![vec![follow(0)], vec![follow(0)]]).ok_or("plan")?;
    let mut bench = bench()?;
    bench.plan = plan;

    assert_eq!(bench.step([40.0, 89.5]), write([40, 40]));
    assert_eq!(bench.step([40.0, 90.0]), write([100, 100]));
    Ok(())
}

#[test]
fn the_limit_holds_while_another_sensor_is_unread() -> TestResult {
    let mut bench = bench()?;
    bench.step([50.0, 50.0]);

    assert_eq!(bench.step([95.0, 0.0]), write([100, 100]));
    Ok(())
}

#[test]
fn leaves_when_someone_else_chooses_a_mode() -> TestResult {
    let mut bench = bench()?;
    let mut balanced = bench.snapshot(&[50.0, 50.0]);
    balanced.power_mode = Some(PowerMode {
        name: String::new(),
        raw: 0xa0,
    });
    let mut g_mode = bench.snapshot(&[50.0, 50.0]);
    g_mode.g_mode = Some(true);

    assert_eq!(
        bench.read(Some(balanced)),
        Decision::Leave(LoopExit::ModeChanged)
    );
    assert_eq!(bench.read(Some(g_mode)), Decision::Leave(LoopExit::GModeOn));
    Ok(())
}

#[test]
fn leaves_when_the_fans_or_sensors_change() -> TestResult {
    let leave = Decision::Leave(LoopExit::HardwareChanged);
    let mut bench = bench()?;
    bench.step([50.0, 50.0]);

    let added = bench.snapshot(&[50.0, 50.0, 50.0]);
    assert_eq!(bench.read(Some(added)), leave);
    let mut swapped = bench.snapshot(&[50.0, 50.0]);
    swapped.temperatures.reverse();
    assert_eq!(bench.read(Some(swapped)), leave);
    let mut fewer_fans = bench.snapshot(&[50.0, 50.0]);
    fewer_fans.fans.pop();
    assert_eq!(bench.read(Some(fewer_fans)), leave);
    Ok(())
}

#[test]
fn three_failed_writes_in_a_row_leave_manual_mode() -> TestResult {
    let mut bench = bench()?;
    let snapshot = bench.snapshot(&[50.0, 50.0]);
    let mut attempt = || {
        let decision = bench
            .state
            .step(&bench.plan, Some(&snapshot), Duration::ZERO);
        assert_eq!(decision, write([50, 50]));
        bench.state.record_write(false)
    };

    assert_eq!(attempt(), None);
    assert_eq!(attempt(), None);
    assert_eq!(attempt(), Some(LoopExit::WriteFailed));
    Ok(())
}

#[test]
fn writes_that_do_not_stay_leave_manual_mode() -> TestResult {
    let mut bench = bench()?;
    bench.step([50.0, 50.0]);

    // Something else keeps putting the fans back.
    for _ in 0..2 {
        bench.shown = [0, 0];
        assert_eq!(bench.step([50.0, 50.0]), write([50, 50]));
    }
    bench.shown = [0, 0];
    assert_eq!(
        bench.step([50.0, 50.0]),
        Decision::Leave(LoopExit::WriteFailed)
    );
    Ok(())
}

#[test]
fn overrides_between_writes_that_stay_still_add_up() -> TestResult {
    let mut bench = bench()?;
    bench.step([50.0, 50.0]);
    for _ in 0..2 {
        bench.shown = [0, 0];
        bench.step([50.0, 50.0]);
        assert_eq!(bench.step([50.0, 50.0]), Decision::Keep);
    }
    bench.shown = [0, 0];
    assert_eq!(
        bench.step([50.0, 50.0]),
        Decision::Leave(LoopExit::WriteFailed)
    );
    Ok(())
}

#[test]
fn every_fan_needs_a_curve() {
    assert!(FanPlan::new(vec![vec![follow(0)], Vec::new()]).is_none());
    assert!(FanPlan::new(Vec::new()).is_none());
}
