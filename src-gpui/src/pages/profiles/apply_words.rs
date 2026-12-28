//! What "Use this profile" will do, and what it came to, in plain words.
//!
//! `PartForecast` and `PartResult` have the shape agreed for `crate::service`,
//! where `ApplyProfile` is not in yet. Use the service's types once it is.

#![cfg_attr(not(test), expect(dead_code, reason = "waits for ApplyProfile"))]

/// What a press will do with one part of a profile.
pub(super) enum PartForecast {
    Write(String),
    Skip(String),
    /// The choice has no such part.
    Nothing,
}

/// The line for a part in the question asked before writing.
pub(super) fn confirm_line(part: &str, forecast: &PartForecast) -> Option<String> {
    match forecast {
        PartForecast::Write(what) => Some(what.clone()),
        PartForecast::Skip(why) => Some(format!("{part}: not changed. {why}")),
        PartForecast::Nothing => None,
    }
}

/// How one part of a profile went.
pub(super) enum PartResult {
    Done,
    Skipped(String),
    Failed(String),
    /// The choice has no such part.
    Nothing,
}

/// The line for a part, and whether nothing went wrong. No line for a part the
/// choice does not have.
pub(super) fn result_line(part: &str, result: &PartResult) -> Option<(String, bool)> {
    match result {
        PartResult::Done => Some((format!("{part}: done."), true)),
        PartResult::Skipped(why) => Some((format!("{part}: not changed. {why}"), false)),
        PartResult::Failed(why) => Some((format!("{part}: failed. {why}"), false)),
        PartResult::Nothing => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skipped_part_is_named_before_writing() {
        let line = |forecast| confirm_line("Fans", &forecast);
        assert_eq!(
            line(PartForecast::Write("Fans go to maximum.".into())),
            Some("Fans go to maximum.".into())
        );
        assert_eq!(
            line(PartForecast::Skip("No way back.".into())),
            Some("Fans: not changed. No way back.".into())
        );
        assert_eq!(line(PartForecast::Nothing), None);
    }

    #[test]
    fn only_a_done_part_is_said_without_a_warning() {
        let line = |result| result_line("Fans", &result);
        assert_eq!(line(PartResult::Done), Some(("Fans: done.".into(), true)));
        assert_eq!(
            line(PartResult::Skipped("No way back.".into())),
            Some(("Fans: not changed. No way back.".into(), false))
        );
        assert_eq!(
            line(PartResult::Failed("Not sent.".into())),
            Some(("Fans: failed. Not sent.".into(), false))
        );
        assert_eq!(line(PartResult::Nothing), None);
    }
}
