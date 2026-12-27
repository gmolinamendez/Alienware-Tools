//! The CPU boost mode of a Windows power plan, through `powercfg`. It is a
//! Windows setting, not Alienware firmware, and it can be read back.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use alien_core::CpuBoost;

use crate::cli::{Run, backend_error, runner};
use crate::control::{PlanAction, PlanBoost, Supply};
use crate::{BackendError, ProcessLimits};

const LIMITS: ProcessLimits = ProcessLimits {
    // Short: restoring the fans may be waiting behind this.
    timeout: Duration::from_secs(3),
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
    /// The copy that ships with Windows, found by its full path.
    pub(crate) fn system() -> Self {
        let program = std::env::var_os("SystemRoot")
            .map(|root| PathBuf::from(root).join(r"System32\powercfg.exe"));
        Self::new(program, runner(LIMITS))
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
        parse(&self.call(&["/qh", plan, SUBGROUP, SETTING])?)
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
