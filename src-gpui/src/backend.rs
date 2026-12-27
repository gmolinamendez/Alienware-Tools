//! The backend that the app reads from. Only the mock is wired up.

use std::sync::Arc;

use alien_backend::{MockBackend, ReadBackend};
use gpui_kit::{App, Global};

struct Backend(Arc<dyn ReadBackend>);

impl Global for Backend {}

/// Call once before the service or any page is built.
pub fn init(cx: &mut App) {
    init_with(Arc::new(MockBackend::default()), cx);
}

pub fn init_with(backend: Arc<dyn ReadBackend>, cx: &mut App) {
    cx.set_global(Backend(backend));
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
    cx.global::<Backend>().0.clone()
}
