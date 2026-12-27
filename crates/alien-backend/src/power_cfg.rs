//! The CPU boost mode of a Windows power plan, through `powercfg`. It is a
//! Windows setting, not Alienware firmware, and it can be read back.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use alien_core::CpuBoost;

use crate::cli::{Run, backend_error, run_with};
use crate::control::{PlanAction, PlanBoost, Supply};
use crate::{BackendError, ProcessLimits, ProcessRunner};

/// Short, because the result of a stop for sleep waits for the CPU step, which
/// follows the fans. That is seven of these at worst: four for a boost write
/// already running (its call and the read-back, each behind a page read), then
/// the restore's deadline, a page read and its own last call.
pub(crate) const CALL_TIMEOUT: Duration = Duration::from_secs(1);
const LIMITS: ProcessLimits = ProcessLimits {
    timeout: CALL_TIMEOUT,
    max_output_bytes: 64 * 1024,
};
const ACTIVE_PLAN: &str = "SCHEME_CURRENT";
const SUBGROUP: &str = "SUB_PROCESSOR";
const SETTING: &str = "PERFBOOSTMODE";
const SETTING_GUID: &str = "be337238-0d82-4146-a960-4f3749d470c7";

pub(crate) struct PowerCfg {
    program: Option<PathBuf>,
    run: Box<Run>,
    /// The runner does not take two calls at once.
    running: Mutex<()>,
}

impl PowerCfg {
    /// The copy that ships with Windows. Without a trusted Windows folder
    /// there is none, and CPU boost mode is not available.
    pub(crate) fn system() -> Self {
        let root = windows_folder();
        let environment = root
            .iter()
            .flat_map(|root| ["SystemRoot", "windir"].map(|name| (name, root.clone().into())))
            .collect();
        let runner = ProcessRunner::new(LIMITS).with_environment(environment);
        Self::new(root.map(program_in), run_with(runner))
    }

    pub(crate) fn new(program: Option<PathBuf>, run: Box<Run>) -> Self {
        Self {
            program,
            run,
            running: Mutex::new(()),
        }
    }

    /// Reads `plan`, or the active plan.
    pub(crate) fn read(&self, plan: Option<&str>) -> Result<PlanBoost, BackendError> {
        let plan = plan.unwrap_or(ACTIVE_PLAN);
        let text = self.call(&["/qh", plan, SUBGROUP, SETTING]);
        // A read changes nothing, so the tool cannot have refused a change.
        parse(&text.map_err(|error| match error {
            BackendError::Rejected => BackendError::Unreadable("CPU boost mode"),
            other => other,
        })?)
    }

    pub(crate) fn write(&self, action: &PlanAction) -> Result<(), BackendError> {
        match action {
            PlanAction::Set { plan, supply, code } => {
                let verb = match supply {
                    Supply::PluggedIn => "/setacvalueindex",
                    Supply::Battery => "/setdcvalueindex",
                };
                self.call(&[verb, plan, SUBGROUP, SETTING, &code.to_string()])
            }
            // Re-activates the plan in use, so that Windows takes up stored
            // values. It never switches plans.
            PlanAction::Activate => self.call(&["/setactive", ACTIVE_PLAN]),
        }
        .map(drop)
    }

    fn call(&self, args: &[&str]) -> Result<String, BackendError> {
        let program = self.program.as_deref().ok_or(BackendError::Unavailable)?;
        let _running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        let output = (self.run)(program, args).map_err(backend_error)?;
        if output.exit_code != Some(0) {
            return Err(BackendError::Rejected);
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

fn program_in(windows: PathBuf) -> PathBuf {
    windows.join(r"System32\powercfg.exe")
}

/// From the machine's registry, which only administrators can change. The
/// `SystemRoot` variable is not used: any program can set it for the user, and
/// this app may run as administrator.
#[cfg(windows)]
fn windows_folder() -> Option<PathBuf> {
    let root = windows_registry::LOCAL_MACHINE
        .open(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .and_then(|key| key.get_string("SystemRoot"))
        .ok()?;
    Some(PathBuf::from(root)).filter(|root| root.is_absolute())
}

#[cfg(not(windows))]
fn windows_folder() -> Option<PathBuf> {
    None
}

/// Reads numbers only: the words depend on the Windows language. The first
/// identifier is the plan's, and the only hexadecimal numbers are the value
/// plugged in and the value on battery, in that order.
fn parse(text: &str) -> Result<PlanBoost, BackendError> {
    let unexpected = BackendError::UnexpectedOutput("power plan setting");
    let words = || text.split_whitespace();
    let plan = words().find(|word| is_guid(word));
    let values: Vec<Option<u32>> = words()
        .filter_map(|word| word.strip_prefix("0x"))
        .map(|digits| u32::from_str_radix(digits, 16).ok())
        .collect();
    match (plan, values.as_slice()) {
        (Some(plan), &[Some(plugged_in), Some(on_battery)]) if text.contains(SETTING_GUID) => {
            Ok(PlanBoost {
                plan: plan.to_owned(),
                boost: CpuBoost {
                    plugged_in,
                    on_battery,
                },
            })
        }
        _ => Err(unexpected),
    }
}

fn is_guid(word: &str) -> bool {
    let groups = word.split('-');
    groups.clone().map(str::len).eq([8, 4, 4, 4, 12])
        && groups.flat_map(str::chars).all(|c| c.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GERMAN: &str =
        "GUID des Energieschemas: 381b4222-f694-41f0-9685-ff5bb260df2e  (Ausbalanciert)
  GUID der Untergruppe: 54533251-82be-4824-96c1-47b60b740d00  (Prozessorenergieverwaltung)
    GUID der Energieeinstellung: be337238-0d82-4146-a960-4f3749d470c7  (Leistungssteigerungsmodus)
      Index der möglichen Einstellung: 005
    Index der aktuellen Wechselstromeinstellung: 0x00000005
    Index der aktuellen Gleichstromeinstellung: 0x00000002
";

    #[cfg(windows)]
    #[test]
    fn a_changed_system_root_variable_has_no_effect() -> std::io::Result<()> {
        const FAKE: &str = "ALIEN_TEST_FAKE_ROOT";
        if let Some(fake) = std::env::var_os(FAKE) {
            assert_eq!(std::env::var_os("SystemRoot"), Some(fake.clone()));
            let program = windows_folder().map(program_in);
            assert!(program.is_some_and(|path| path.is_file() && !path.starts_with(fake)));
            return Ok(());
        }
        // Setting a variable in this process is unsafe, so a copy of the test
        // program runs this test with it already changed.
        let output = std::process::Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "power_cfg::tests::a_changed_system_root_variable_has_no_effect",
            ])
            .env("SystemRoot", r"C:\fake")
            .env(FAKE, r"C:\fake")
            .output()?;
        let report = String::from_utf8_lossy(&output.stdout);
        assert!(report.contains("1 passed"), "{report}");
        Ok(())
    }

    #[test]
    fn reads_the_plan_and_both_values_in_any_language() -> Result<(), BackendError> {
        let read = parse(GERMAN)?;

        assert_eq!(read.plan, "381b4222-f694-41f0-9685-ff5bb260df2e");
        assert_eq!((read.boost.plugged_in, read.boost.on_battery), (5, 2));
        Ok(())
    }

    #[test]
    fn refuses_output_without_exactly_two_values_of_this_setting() {
        let one_value = GERMAN.replace("0x00000002", "");
        let other_setting = GERMAN.replace(SETTING_GUID, "00000000-0000-0000-0000-000000000000");

        for text in ["", &one_value, &other_setting] {
            assert!(parse(text).is_err(), "{text}");
        }
    }
}
