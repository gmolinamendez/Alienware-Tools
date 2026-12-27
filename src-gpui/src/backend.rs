//! The backend the app reads from and writes to: the mock, unless the app was
//! started with `--hardware`.

use std::sync::Arc;

use alien_backend::{CliBackend, MockBackend, ProcessLimits, ReadBackend, ThermalWriter};
use gpui_kit::{App, Global};

use crate::service::options::Tools;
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
    description: &'static str,
}

impl Global for Backend {}

/// Call once before the service or any page is built.
pub fn init(cx: &mut App) {
    init_with_writer(Arc::new(MockBackend::default()), cx);
}

/// The real computer, through the vendor tools. Only for `--hardware`.
pub fn init_hardware(tools: Tools, cx: &mut App) {
    init_with_writer(Arc::new(hardware(tools)), cx);
    cx.global_mut::<Backend>().description = "Hardware: the vendor tools";
}

/// Read-only: control cannot be enabled.
pub fn init_with(reader: Arc<dyn ReadBackend>, cx: &mut App) {
    let writer = None;
    let description = MOCK;
    cx.set_global(Backend {
        reader,
        writer,
        description,
    });
}

pub fn init_with_writer<B: ThermalWriter + 'static>(backend: Arc<B>, cx: &mut App) {
    cx.set_global(Backend {
        reader: backend.clone(),
        writer: Some(backend),
        description: MOCK,
    });
}

const MOCK: &str = "Mock backend: no hardware is read";

/// Which backend this run uses, for the status bar.
pub fn description(cx: &App) -> &'static str {
    cx.global::<Backend>().description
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
