//! The backend that pages read from. Only the mock is wired up.

use std::sync::Arc;

use alien_backend::{MockBackend, ReadBackend};
use gpui_kit::{App, Global};

struct Backend(Arc<dyn ReadBackend>);

impl Global for Backend {}

/// Call once before any page is built.
pub fn init(cx: &mut App) {
    cx.set_global(Backend(Arc::new(MockBackend::default())));
}

/// A handle to move into a background task. Reads block, so never call them
/// on the UI thread:
///
/// ```ignore
/// let backend = backend(cx);
/// cx.background_spawn(async move { backend.thermal_snapshot() })
/// ```
pub fn backend(cx: &App) -> Arc<dyn ReadBackend> {
    cx.global::<Backend>().0.clone()
}
