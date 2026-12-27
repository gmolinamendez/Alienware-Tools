//! The limit on the time without a good reading, as the runner applies it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::*;

/// A new probe and a state read of the scripted backend, each after its wait.
const LONGEST_READ: Duration = Duration::from_millis(2100);

fn start_with(
    interval: Duration,
    max_reading_gap: Duration,
) -> Result<(Rig, bool), Box<dyn std::error::Error>> {
    let (rig, permit) = warm()?;
    let settings = LoopSettings {
        interval,
        max_reading_gap,
        ..SETTINGS
    };
    let control = Arc::clone(&rig.control);
    let refused = match FanLoop::start(control, &permit, plan()?, settings, events()) {
        Err(StartError::ReadingGapTooShort) => true,
        Err(error) => return Err(error.into()),
        Ok(_) => false,
    };
    Ok((rig, refused))
}

#[test]
fn the_limit_must_exceed_the_interval_and_the_longest_read() -> TestResult {
    let gap = Duration::from_secs(10);
    let longest_interval = gap - LONGEST_READ;
    let millisecond = Duration::from_millis(1);

    let (rig, refused) = start_with(longest_interval, gap)?;
    assert!(refused);
    assert_eq!(rig.writes(), ["setpower=2"]);
    assert!(!start_with(longest_interval - millisecond, gap)?.1);
    // The read alone is longer than this limit.
    assert!(start_with(millisecond, Duration::from_secs(2))?.1);
    Ok(())
}

#[test]
fn a_reading_that_arrives_late_leaves_manual_mode() -> TestResult {
    let (rig, mut engine) = engine()?;
    engine.state = LoopState::new(Duration::from_millis(200));
    rig.machine().read_delay = Duration::from_millis(400);
    engine.last_reading = Instant::now();

    assert_eq!(engine.tick(), Some(LoopExit::ReadFailed));
    Ok(())
}

#[test]
fn each_step_is_timed_from_the_one_before() -> TestResult {
    let (rig, mut engine) = engine()?;
    engine.state = LoopState::new(Duration::from_secs(5));
    rig.machine().temperatures = vec![50, -1];
    let earlier = Instant::now().checked_sub(Duration::from_secs(3));
    engine.last_reading = earlier.ok_or("clock")?;

    assert_eq!(engine.tick(), None);
    assert_eq!(engine.tick(), None);
    Ok(())
}

#[test]
fn the_loop_waits_only_briefly_for_a_busy_tool() -> TestResult {
    let (rig, mut engine) = engine()?;
    assert_eq!(engine.tick(), None);
    rig.machine().stays_busy = true;
    let started = Instant::now();

    assert_eq!(engine.tick(), None);

    assert!(started.elapsed() < Duration::from_secs(5));
    Ok(())
}
