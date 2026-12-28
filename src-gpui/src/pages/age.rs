//! When a reading counts as old, and how its age reads.

use std::time::Duration;

use crate::service::Service;

/// A reading may always be this old, however short the interval.
const SHORTEST_LIMIT: Duration = Duration::from_secs(10);
/// Reads that may be missed before the reading counts as old.
const MISSED_READS: u32 = 3;

/// The age of the reading, if it is old: the latest read failed, monitoring is
/// off, or none has arrived for several intervals.
pub fn of_old_reading(service: &Service) -> Option<String> {
    let telemetry = service.telemetry();
    let age = telemetry.age()?;
    let monitoring = &service.config().config().settings.monitoring;
    let limit = limit(service.reading_interval());
    let old = telemetry.error().is_some() || !monitoring.enabled || age > limit;
    old.then(|| text(age))
}

/// How old a reading may be before it counts as old.
fn limit(interval: Duration) -> Duration {
    (interval * MISSED_READS).max(SHORTEST_LIMIT)
}

fn text(age: Duration) -> String {
    match age.as_secs() {
        seconds @ 0..60 => format!("{seconds} s"),
        seconds @ 60..3600 => format!("{} min", seconds / 60),
        seconds => format!("{} h", seconds / 3600),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reading_is_old_after_three_missed_reads_but_never_within_ten_seconds() {
        let after = |seconds| limit(Duration::from_secs(seconds)).as_secs();
        assert_eq!([after(1), after(5), after(60)], [10, 15, 180]);
    }

    #[test]
    fn an_age_reads_in_one_unit() {
        let read = |seconds| text(Duration::from_secs(seconds));
        assert_eq!(
            [read(0), read(59), read(60), read(3600)],
            ["0 s", "59 s", "1 min", "1 h"]
        );
    }
}
