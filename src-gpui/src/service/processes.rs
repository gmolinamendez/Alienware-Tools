//! The names of the running programs, to see whether the old apps are among
//! them. Nothing is started and nothing is closed.

use std::sync::Arc;

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

/// Lists the file names of the running programs. Blocks. An empty list means
/// the list could not be read.
pub(crate) type Processes = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

/// The programs on this computer.
pub(crate) fn of_this_computer() -> Processes {
    Arc::new(running)
}

/// For the mock backend, which has no fans another program could fight over.
pub(crate) fn none_to_fear() -> Processes {
    Arc::new(|| vec!["alien-gpui.exe".to_owned()])
}

fn running() -> Vec<String> {
    let mut system = System::new();
    system.refresh_processes_specifics(ProcessesToUpdate::All, ProcessRefreshKind::new());
    let processes = system.processes().values();
    processes
        .map(|process| process.name().to_string_lossy().into_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_of_this_computer_holds_this_test() -> Result<(), Box<dyn std::error::Error>> {
        let this = std::env::current_exe()?;
        let name = this.file_name().ok_or("no file name")?.to_string_lossy();

        let listed = of_this_computer()();

        assert!(listed.iter().any(|one| one.eq_ignore_ascii_case(&name)));
        Ok(())
    }
}
