//! Readings in the background, at the configured interval.

use std::sync::Arc;
use std::time::{Duration, Instant};

use alien_backend::{BackendError, ReadBackend};
use alien_core::{Capabilities, ThermalSnapshot};
use gpui_kit::{AppContext as _, Context};

use super::{Phase, Service};

/// The file may ask for any interval, so it is held to these.
const SHORTEST_PAUSE: Duration = Duration::from_millis(500);
const LONGEST_PAUSE: Duration = Duration::from_secs(60);
/// A reading may always be this old, however short the interval.
const SHORTEST_LIMIT: Duration = Duration::from_secs(10);
/// The shortest pause while only the icon next to the clock shows readings:
/// each one starts the vendor tool again.
const HIDDEN_PAUSE: Duration = Duration::from_secs(10);
/// Reads that may be missed before the reading counts as old.
const MISSED_READS: u32 = 3;

/// How old a reading may be before it counts as old.
fn old_after(interval: Duration) -> Duration {
    (interval * MISSED_READS).max(SHORTEST_LIMIT)
}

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

    /// A step of the fan loop, which reads for everyone while it runs.
    pub(super) fn accept_step(&mut self, snapshot: Option<ThermalSnapshot>) {
        let unread = BackendError::Unreadable("the computer's state");
        self.accept(Reading {
            capabilities: None,
            snapshot: snapshot.ok_or(unread),
        });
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

    /// The pause between two readings: the configured interval, held to what
    /// the service allows.
    pub fn reading_interval(&self) -> Duration {
        let settings = &self.config.config().settings.monitoring;
        let asked = Duration::from_millis(settings.polling_interval.milliseconds().into());
        asked.clamp(SHORTEST_PAUSE, LONGEST_PAUSE)
    }

    /// The age of the reading, if it is old: the latest read failed,
    /// monitoring is off, or none has arrived for several intervals.
    pub fn old_reading_age(&self) -> Option<Duration> {
        let age = self.telemetry.age()?;
        let monitoring = &self.config.config().settings.monitoring;
        let limit = self.old_limit();
        let old = self.telemetry.error().is_some() || !monitoring.enabled || age > limit;
        old.then_some(age)
    }

    pub(super) fn old_limit(&self) -> Duration {
        old_after(self.pause())
    }

    /// One reading outside the usual pauses.
    pub(crate) fn read_now(&mut self, cx: &mut Context<Self>) {
        self.read(cx);
    }

    /// Reads if a read is due, and says how long to wait for the next one.
    fn poll(&mut self, cx: &mut Context<Self>) -> Duration {
        if self.window_visible || self.read_while_hidden {
            self.read(cx);
        }
        self.pause()
    }

    /// The pause until the next reading: longer while the window is hidden.
    fn pause(&self) -> Duration {
        let interval = self.reading_interval();
        if self.window_visible {
            interval
        } else {
            interval.max(HIDDEN_PAUSE)
        }
    }

    /// One read at a time. Nothing is read while the fan loop reads, or while
    /// monitoring is off and control is too.
    pub(super) fn read(&mut self, cx: &mut Context<Self>) {
        let monitoring = self.config.config().settings.monitoring.enabled;
        let wanted = monitoring || self.control.phase() != Phase::Off;
        if self.reading || !wanted || self.control.curves_running() {
            return;
        }
        self.reading = true;
        let writes_before = self.control.mode_writes();
        let backend = self.backend.clone();
        let ask_capabilities = self.telemetry.capabilities.is_none();
        let reading = cx.background_spawn(async move { take(&*backend, ask_capabilities) });
        cx.spawn(async move |service, cx| {
            let reading = reading.await;
            // Fails only if the service is gone.
            let _ = service.update(cx, |service, cx| {
                service.reading = false;
                let read = reading.snapshot.as_ref().ok();
                let mode = read.and_then(|read| read.power_mode.as_ref());
                // Started while curves held manual mode, and delivered after
                // they were left, it would report that mode as another's.
                let is_current = service.control.mode_writes() == writes_before;
                if let Some(mode) = mode.filter(|_| is_current) {
                    service.control.notice_mode(mode.raw);
                }
                service.telemetry.accept(reading);
                service.expect_codes();
                cx.notify();
            });
        })
        .detach();
    }

    /// The icon next to the clock shows readings while the window is hidden.
    pub(crate) fn keep_reading_while_hidden(&mut self) {
        self.read_while_hidden = true;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reading_is_old_after_three_missed_reads_but_never_within_ten_seconds() {
        let after = |seconds| old_after(Duration::from_secs(seconds)).as_secs();
        assert_eq!([after(1), after(5), after(60)], [10, 15, 180]);
    }
}
