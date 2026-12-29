//! The old apps set fans too, so control does not start while one runs.

/// Compared by file name, without case. `alien-mon` only reads, and the
/// vendor's command line tools, which this app runs itself, are not listed.
const OLD_FAN_APPS: [&str; 2] = ["alienfan-gui.exe", "alienrgb-gui.exe"];

const CLOSE_FIRST: &str = "Close Alienware Fan Control and AlienRGB Control first. Two programs \
                           would fight over the fans.";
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

/// Why the lights may not be changed with these programs running, if they may
/// not.
pub(in crate::service) fn light_refusal(running: &[String]) -> Option<&'static str> {
    if running.is_empty() {
        return Some("the running programs could not be checked");
    }
    let old = running
        .iter()
        .any(|name| name.eq_ignore_ascii_case("alienrgb-gui.exe"));
    old.then_some("close AlienRGB Control first")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running(names: &[&str]) -> Vec<String> {
        names.iter().map(|&name| name.to_owned()).collect()
    }

    #[test]
    fn an_old_fan_app_is_refused_whatever_its_case() {
        for name in ["alienfan-gui.exe", "AlienFan-GUI.EXE", "alienrgb-gui.exe"] {
            assert_eq!(
                refusal(&running(&["a.exe", name])),
                Some(CLOSE_FIRST),
                "{name}"
            );
        }
    }

    #[test]
    fn other_programs_are_not_refused() {
        let others = ["alienfan-cli.exe", "alien-mon.exe", "my-alienrgb-gui.exe"];

        assert_eq!(refusal(&running(&others)), None);
    }

    #[test]
    fn an_empty_list_is_a_failed_check() {
        assert_eq!(refusal(&[]), Some(NOT_CHECKED));
    }
}
