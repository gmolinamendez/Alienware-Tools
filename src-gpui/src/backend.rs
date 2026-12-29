//! The backend the app reads from and writes to: the mock, unless the app was
//! started with `--hardware`.

use std::sync::Arc;

use alien_backend::{
    CliBackend, LightingWriter, MockBackend, ProcessLimits, ReadBackend, ThermalWriter,
};
use gpui_kit::{App, Global};

use crate::service::helper::Guardian;
use crate::service::options::Tools;
use crate::service::processes::{self, Processes};
use crate::service::timing::TOOL_TIMEOUT;

const TOOL_OUTPUT_LIMIT: usize = 64 * 1024;

pub(crate) fn hardware(tools: Tools) -> CliBackend {
    let limits = ProcessLimits {
        timeout: TOOL_TIMEOUT,
        max_output_bytes: TOOL_OUTPUT_LIMIT,
    };
    CliBackend::new(tools.fan, tools.lights, limits)
}

struct Backend {
    reader: Arc<dyn ReadBackend>,
    writer: Option<Arc<dyn ThermalWriter>>,
    light_writer: Option<Arc<dyn LightingWriter>>,
    description: &'static str,
    processes: Processes,
    guardian: Option<Guardian>,
}

impl Global for Backend {}

/// Call once before the service or any page is built.
pub fn init(cx: &mut App) {
    let mock = Arc::new(MockBackend::default());
    init_with_writer(mock.clone(), cx);
    set_light_writer(mock, cx);
}

/// The real computer, through the vendor tools. Only for `--hardware`.
pub fn init_hardware(tools: Tools, cx: &mut App) {
    let real = Arc::new(hardware(tools));
    init_with_writer(real.clone(), cx);
    set_light_writer(real, cx);
    let backend = cx.global_mut::<Backend>();
    backend.description = "Hardware: the vendor tools";
    backend.processes = processes::of_this_computer();
}

/// Read-only: control cannot be enabled.
pub fn init_with(reader: Arc<dyn ReadBackend>, cx: &mut App) {
    let writer = None;
    let description = MOCK;
    cx.set_global(Backend {
        reader,
        writer,
        light_writer: None,
        description,
        processes: processes::none_to_fear(),
        guardian: None,
    });
}

/// For the mock and tests: the old apps are not looked for. The real computer
/// must go through [`init_hardware`].
pub fn init_with_writer<B: ThermalWriter + 'static>(backend: Arc<B>, cx: &mut App) {
    cx.set_global(Backend {
        reader: backend.clone(),
        writer: Some(backend),
        light_writer: None,
        description: MOCK,
        processes: processes::none_to_fear(),
        guardian: None,
    });
}

/// Call between the backend and the service. Without it lights cannot be
/// changed.
pub(crate) fn set_light_writer(writer: Arc<dyn LightingWriter>, cx: &mut App) {
    cx.global_mut::<Backend>().light_writer = Some(writer);
}

const MOCK: &str = "Mock backend: no hardware is read";

/// Which backend this run uses, for the status bar.
pub fn description(cx: &App) -> &'static str {
    cx.global::<Backend>().description
}

/// For the service alone, to look for the old apps.
pub(crate) fn processes(cx: &App) -> Processes {
    cx.global::<Backend>().processes.clone()
}

/// Call between the backend and the service.
pub(crate) fn set_guardian(guardian: Guardian, cx: &mut App) {
    cx.global_mut::<Backend>().guardian = Some(guardian);
}

/// For the service alone, which takes it over.
pub(crate) fn take_guardian(cx: &mut App) -> Option<Guardian> {
    cx.global_mut::<Backend>().guardian.take()
}

/// Call between the backend and the service.
#[cfg(test)]
pub(crate) fn set_processes(processes: Processes, cx: &mut App) {
    cx.global_mut::<Backend>().processes = processes;
}

/// A handle to move into a background task. Reads block, so never call them
/// on the UI thread. Prefer [`crate::service::state`], which already reads in
/// the background and does not compete with the fan loop.
///
/// ```ignore
/// let backend = backend(cx);
/// cx.background_spawn(async move { backend.lighting_inventory() })
/// ```
pub fn backend(cx: &App) -> Arc<dyn ReadBackend> {
    cx.global::<Backend>().reader.clone()
}

/// For the service alone: every write goes through its control session.
pub(crate) fn writer(cx: &App) -> Option<Arc<dyn ThermalWriter>> {
    cx.global::<Backend>().writer.clone()
}

/// For the service alone, which wraps it in the guarded control.
pub(crate) fn light_writer(cx: &App) -> Option<Arc<dyn LightingWriter>> {
    cx.global::<Backend>().light_writer.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Otherwise the old apps are not noticed on real hardware. No tool runs:
    /// nothing reads until the service is started.
    #[gpui_kit::test]
    fn real_hardware_looks_at_this_computer(cx: &mut gpui_kit::TestAppContext) {
        let tools = Tools {
            fan: "C:\\none\\alienfan-cli.exe".into(),
            lights: "C:\\none\\alienrgb-cli.exe".into(),
        };
        let this = std::env::current_exe().ok();
        let this = this.as_deref().and_then(std::path::Path::file_name);

        let listed = cx.update(|cx| {
            init_hardware(tools, cx);
            processes(cx)()
        });

        assert!(listed.iter().any(|name| Some(name.as_ref()) == this));
    }
}
