//! The light devices and their lights, read only when a page asks.

use std::sync::Arc;

use alien_backend::BackendError;
use alien_core::LightingInventory;
use gpui_kit::{AppContext as _, Context};

use super::Service;

/// The latest inventory. A failed read keeps the one before it, so check the
/// error as well.
#[derive(Debug, Default)]
pub struct Lighting {
    inventory: Option<LightingInventory>,
    loading: bool,
    error: Option<Arc<BackendError>>,
}

impl Lighting {
    pub fn inventory(&self) -> Option<&LightingInventory> {
        self.inventory.as_ref()
    }

    /// Whether a read is running.
    pub fn loading(&self) -> bool {
        self.loading
    }

    /// Why the latest read failed, if it did.
    pub fn error(&self) -> Option<&Arc<BackendError>> {
        self.error.as_ref()
    }
}

impl Lighting {
    /// For a read made elsewhere, which is newer than the one here.
    pub(super) fn replace(&mut self, inventory: LightingInventory) {
        self.inventory = Some(inventory);
        self.error = None;
    }
}

impl Service {
    /// One read at a time. The monitoring setting is about fans and sensors,
    /// so it does not stop this.
    pub(super) fn read_lighting(&mut self, cx: &mut Context<Self>) {
        if self.lighting.loading {
            return;
        }
        self.lighting.loading = true;
        cx.notify();
        let backend = self.backend.clone();
        let reading = cx.background_spawn(async move { backend.lighting_inventory() });
        cx.spawn(async move |service, cx| {
            let read = reading.await;
            // Fails only if the service is gone.
            let _ = service.update(cx, |service, cx| {
                service.lighting.loading = false;
                match read {
                    Ok(inventory) => {
                        service.lighting.inventory = Some(inventory);
                        service.lighting.error = None;
                    }
                    Err(error) => service.lighting.error = Some(Arc::new(error)),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
