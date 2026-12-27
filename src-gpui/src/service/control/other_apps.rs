//! The old apps set fans too, so control does not start while one runs.

/// Compared by file name, without case. The vendor's command line tool, which
/// this app runs itself, is not one of them.
const OLD_FAN_APPS: [&str; 2] = ["alienfan-gui.exe", "alien-mon.exe"];

const CLOSE_FIRST: &str =
    "Close the old AlienFan app first. Two programs would fight over the fans.";
const NOT_CHECKED: &str = "The running programs could not be checked, so nothing was started.";

pub(super) fn old_fan_app_runs(running: &[String]) -> bool {
    running.iter().any(|name| {
        OLD_FAN_APPS
            .iter()
            .any(|old| name.eq_ignore_ascii_case(old))
    })
}

/// Why control may not start with these programs running, if it may not.
pub(super) fn refusal(running: &[String]) -> Option<&'static str> {
    if running.is_empty() {
        return Some(NOT_CHECKED);
    }
    old_fan_app_runs(running).then_some(CLOSE_FIRST)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running(names: &[&str]) -> Vec<String> {
        names.iter().map(|&name| name.to_owned()).collect()
    }

    #[test]
    fn an_old_fan_app_is_refused_whatever_its_case() {
        for name in ["alienfan-gui.exe", "AlienFan-GUI.EXE", "alien-mon.exe"] {
            assert_eq!(
                refusal(&running(&["a.exe", name])),
                Some(CLOSE_FIRST),
                "{name}"
            );
        }
    }

    #[test]
    fn other_programs_are_not_refused() {
        let others = ["alienfan-cli.exe", "alienrgb-gui.exe", "my-alien-mon.exe"];

        assert_eq!(refusal(&running(&others)), None);
    }

    #[test]
    fn an_empty_list_is_a_failed_check() {
        assert_eq!(refusal(&[]), Some(NOT_CHECKED));
    }
}
