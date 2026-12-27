//! Readings in the background, at the configured interval.

use std::sync::Arc;
use std::time::{Duration, Instant};

use alien_backend::{BackendError, ReadBackend};
use alien_core::{Capabilities, ThermalSnapshot};
use gpui_kit::{AppContext as _, Context};

use super::Service;

/// The file may ask for any interval, so it is held to these.
const SHORTEST_PAUSE: Duration = Duration::from_millis(500);
const LONGEST_PAUSE: Duration = Duration::from_secs(60);

/// The latest reading, with its age and the latest error. A failed read keeps
/// the reading before it, so check the error and the age before trusting it.
#[derive(Debug, Clone, Default)]
pub struct Telemetry {
    capabilities: Option<Capabilities>,
    snapshot: Option<ThermalSnapshot>,
    taken_at: Option<Instant>,
    error: Option<Arc<BackendError>>,
    reads: u64,
}

impl Telemetry {
    /// How many reads have ended, failed ones too. A page that keeps a history
    /// records one sample each time this changes, not on every notification.
    pub fn reads(&self) -> u64 {
        self.reads
    }

    /// `None` until the machine has been asked successfully.
    pub fn capabilities(&self) -> Option<Capabilities> {
        self.capabilities
    }

    pub fn snapshot(&self) -> Option<&ThermalSnapshot> {
        self.snapshot.as_ref()
    }

    /// How long ago [`snapshot`](Self::snapshot) was read.
    pub fn age(&self) -> Option<Duration> {
        self.taken_at.map(|taken| taken.elapsed())
    }

    /// Why the latest read failed, if it did.
    pub fn error(&self) -> Option<&Arc<BackendError>> {
        self.error.as_ref()
    }

    fn accept(&mut self, reading: Reading) {
        self.reads += 1;
        self.capabilities = reading.capabilities.or(self.capabilities);
        match reading.snapshot {
            Ok(snapshot) => {
                self.snapshot = Some(snapshot);
                self.taken_at = Some(Instant::now());
                self.error = None;
            }
            Err(error) => self.error = Some(Arc::new(error)),
        }
    }
}

struct Reading {
    capabilities: Option<Capabilities>,
    snapshot: Result<ThermalSnapshot, BackendError>,
}

/// Blocks.
fn take(backend: &dyn ReadBackend, ask_capabilities: bool) -> Reading {
    let capabilities = ask_capabilities.then(|| backend.capabilities());
    Reading {
        capabilities: capabilities.and_then(Result::ok),
        snapshot: backend.thermal_snapshot(),
    }
}

impl Service {
    /// Starts over, so that a changed interval applies at once.
    pub(super) fn restart_polling(&mut self, cx: &mut Context<Self>) {
        self.polling = cx.spawn(async move |service, cx| {
            // Ends when the service is gone.
            while let Ok(pause) = service.update(cx, |service, cx| service.poll(cx)) {
                cx.background_executor().timer(pause).await;
            }
        });
    }

    /// Reads if a read is due, and says how long to wait for the next one.
    fn poll(&mut self, cx: &mut Context<Self>) -> Duration {
        if self.window_visible {
            self.read(cx);
        }
        let settings = &self.config.config().settings.monitoring;
        let asked = Duration::from_millis(settings.polling_interval.milliseconds().into());
        asked.clamp(SHORTEST_PAUSE, LONGEST_PAUSE)
    }

    /// One read at a time. Nothing is read while monitoring is off.
    pub(super) fn read(&mut self, cx: &mut Context<Self>) {
        if self.reading || !self.config.config().settings.monitoring.enabled {
            return;
        }
        self.reading = true;
        let backend = self.backend.clone();
        let ask_capabilities = self.telemetry.capabilities.is_none();
        let reading = cx.background_spawn(async move { take(&*backend, ask_capabilities) });
        cx.spawn(async move |service, cx| {
            let reading = reading.await;
            // Fails only if the service is gone.
            let _ = service.update(cx, |service, cx| {
                service.reading = false;
                service.telemetry.accept(reading);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn set_window_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        let shown = visible && !self.window_visible;
        self.window_visible = visible;
        // A reading is due at once, not after what is left of the pause.
        if shown && !self.config.loading() {
            self.restart_polling(cx);
        }
    }
}
