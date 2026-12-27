//! The backend the app reads from and writes to. Only the mock is wired up.

use std::sync::Arc;

use alien_backend::{MockBackend, ReadBackend, ThermalWriter};
use gpui_kit::{App, Global};

struct Backend {
    reader: Arc<dyn ReadBackend>,
    writer: Option<Arc<dyn ThermalWriter>>,
}

impl Global for Backend {}

/// Call once before the service or any page is built.
pub fn init(cx: &mut App) {
    init_with_writer(Arc::new(MockBackend::default()), cx);
}

/// Read-only: control cannot be enabled.
pub fn init_with(reader: Arc<dyn ReadBackend>, cx: &mut App) {
    let writer = None;
    cx.set_global(Backend { reader, writer });
}

pub fn init_with_writer<B: ThermalWriter + 'static>(backend: Arc<B>, cx: &mut App) {
    cx.set_global(Backend {
        reader: backend.clone(),
        writer: Some(backend),
    });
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
