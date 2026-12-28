//! What a started program may see of its surroundings. The app may run as
//! administrator, and a program looks for a DLL it names without a path in its
//! current folder and on `PATH` too. Anyone who could steer either would get
//! the app's rights, so neither is taken from the caller.

use std::ffi::OsString;
use std::path::{Component, PathBuf};

/// The variables a started program gets, and no others. Without a Windows
/// folder there are none.
pub(super) fn system_variables() -> Vec<(&'static str, OsString)> {
    let Some(windows) = windows_folder() else {
        return Vec::new();
    };
    let drive = windows.components().next().and_then(|first| match first {
        Component::Prefix(prefix) => Some(prefix.as_os_str().to_owned()),
        _ => None,
    });
    let mut variables = vec![
        ("SystemRoot", windows.clone().into_os_string()),
        ("windir", windows.clone().into_os_string()),
        ("PATH", windows.join("System32").into_os_string()),
    ];
    variables.extend(drive.map(|drive| ("SystemDrive", drive)));
    variables
}

/// From the machine's registry, which only administrators can change. The
/// `SystemRoot` variable is not used: any program can set it for the user.
#[cfg(windows)]
pub(crate) fn windows_folder() -> Option<PathBuf> {
    let root = windows_registry::LOCAL_MACHINE
        .open(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion")
        .and_then(|key| key.get_string("SystemRoot"))
        .ok()?;
    Some(PathBuf::from(root)).filter(|root| root.is_absolute())
}

#[cfg(not(windows))]
pub(crate) fn windows_folder() -> Option<PathBuf> {
    None
}
