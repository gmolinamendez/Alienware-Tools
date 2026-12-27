//! The override window, the reading time limit and missed reads.

use std::time::Duration;

use super::*;

/// The bench allows 60 seconds without a good reading.
const MOST: Duration = Duration::from_secs(40);

impl Bench {
    fn after(&mut self, seconds: u64, temperatures: Option<[f32; 2]>) -> Decision {
        let snapshot = temperatures.map(|temperatures| self.snapshot(&temperatures));
        let elapsed = Duration::from_secs(seconds);
        self.state.step(&self.plan, snapshot.as_ref(), elapsed)
    }
}

/// Another program clears the fans before these readings.
fn overridden_at(readings: [u32; 3]) -> Result<Decision, &'static str> {
    let mut bench = bench()?;
    bench.step([50.0, 60.0]);
    let mut decision = Decision::Keep;
    for reading in 1..=readings[2] {
        if readings.contains(&reading) {
            bench.shown = [0, 0];
        }
        decision = bench.step([50.0, 60.0]);
    }
    Ok(decision)
}

#[test]
fn only_overrides_within_the_last_twenty_readings_count() -> TestResult {
    let leave = Decision::Leave(LoopExit::WriteFailed);
    assert_eq!(overridden_at([1, 10, 20])?, leave);
    assert_eq!(overridden_at([1, 10, 21])?, write([50, 60]));
    Ok(())
}

#[test]
fn a_late_reading_counts_as_failed() -> TestResult {
    let mut bench = bench()?;
    assert_eq!(bench.after(60, Some([50.0, 60.0])), write([50, 60]));
    let late = bench.after(61, Some([50.0, 60.0]));
    assert_eq!(late, Decision::Leave(LoopExit::ReadFailed));
    Ok(())
}

#[test]
fn missed_readings_add_up_to_the_time_limit() -> TestResult {
    let mut bench = bench()?;
    bench.step([50.0, 60.0]);
    bench.state.record_write(true);
    assert_eq!(bench.after(MOST.as_secs(), None), Decision::Keep);
    let second = bench.after(MOST.as_secs(), None);
    assert_eq!(second, Decision::Leave(LoopExit::ReadFailed));
    Ok(())
}

#[test]
fn only_a_good_reading_starts_the_time_again() -> TestResult {
    let mut good = bench()?;
    good.after(40, Some([50.0, 60.0]));
    let next = good.after(40, Some([50.0, 60.0]));
    assert_ne!(next, Decision::Leave(LoopExit::ReadFailed));

    let mut unread = bench()?;
    unread.after(40, Some([50.0, -1.0]));
    let next = unread.after(40, Some([50.0, -1.0]));
    assert_eq!(next, Decision::Leave(LoopExit::ReadFailed));
    Ok(())
}

#[test]
fn a_late_reading_still_reports_another_mode() -> TestResult {
    let mut bench = bench()?;
    let mut snapshot = bench.snapshot(&[50.0, 60.0]);
    snapshot.g_mode = Some(true);
    let late = Duration::from_secs(61);
    let decision = bench.state.step(&bench.plan, Some(&snapshot), late);
    assert_eq!(decision, Decision::Leave(LoopExit::GModeOn));
    Ok(())
}

#[test]
fn a_missed_read_repeats_a_write_that_was_not_confirmed() -> TestResult {
    let mut bench = bench()?;
    assert_eq!(bench.after(0, Some([50.0, 60.0])), write([50, 60]));
    bench.state.record_write(false);
    assert_eq!(bench.after(0, None), write([50, 60]));
    bench.state.record_write(true);
    assert_eq!(bench.after(0, None), Decision::Keep);
    Ok(())
}
