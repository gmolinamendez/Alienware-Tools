//! What a press on "Use this profile" came to, in plain words.
//!
//! `PartResult` is the shape asked of `ApplyProfile`, which is not in yet. Use
//! the service's type here once it is.

#![cfg_attr(not(test), expect(dead_code, reason = "waits for ApplyProfile"))]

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
