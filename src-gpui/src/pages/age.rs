//! When a reading counts as old, and how its age reads.

use std::time::Duration;

use crate::service::Service;

/// The age of the reading, if [`Service::old_reading_age`] counts it as old.
pub fn of_old_reading(service: &Service) -> Option<String> {
    service.old_reading_age().map(text)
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
    fn an_age_reads_in_one_unit() {
        let read = |seconds| text(Duration::from_secs(seconds));
        assert_eq!(
            [read(0), read(59), read(60), read(3600)],
            ["0 s", "59 s", "1 min", "1 h"]
        );
    }
}
