//! The service against a counting backend and a store in a temporary folder.

mod apply_profile;
mod config;
mod control;
mod curves;
mod faults;
mod full_gaming;
mod lights;
mod lights_guards;
mod old_apps;
mod power_button;
mod problems;
mod remembered;
mod tuning;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use alien_backend::{BackendError, MockBackend, ReadBackend};
use alien_core::{AppConfig, Capabilities, LightingInventory, ThermalSnapshot};
use alien_store::Store;
use gpui_kit::TestAppContext;

use super::{Request, send, state};

/// The mock, counting state reads, which can be made to fail.
#[derive(Default)]
struct Counting {
    mock: MockBackend,
    reads: AtomicU32,
    lighting_reads: AtomicU32,
    fails: AtomicBool,
}

impl ReadBackend for Counting {
    fn capabilities(&self) -> Result<Capabilities, BackendError> {
        self.mock.capabilities()
    }

    fn thermal_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        if self.fails.load(Ordering::SeqCst) {
            return Err(BackendError::Unavailable);
        }
        self.mock.thermal_snapshot()
    }

    fn lighting_inventory(&self) -> Result<LightingInventory, BackendError> {
        self.lighting_reads.fetch_add(1, Ordering::SeqCst);
        if self.fails.load(Ordering::SeqCst) {
            return Err(BackendError::Unavailable);
        }
        self.mock.lighting_inventory()
    }
}

fn start(store: Option<Store>, cx: &mut TestAppContext) -> Arc<Counting> {
    let backend = Arc::new(Counting::default());
    let shared = backend.clone();
    cx.update(|cx| {
        crate::backend::init_with(shared, cx);
        super::init(store, cx);
    });
    cx.run_until_parked();
    backend
}

fn reads(backend: &Counting) -> u32 {
    backend.reads.load(Ordering::SeqCst)
}

fn pass(time: Duration, cx: &mut TestAppContext) {
    cx.executor().advance_clock(time);
    cx.run_until_parked();
}

struct Folder(PathBuf);

impl Folder {
    fn new() -> std::io::Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("alien-service-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        if path.exists() {
            std::fs::remove_dir_all(&path)?;
        }
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    fn store(&self) -> Store {
        Store::new(&self.0)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // A leftover temporary folder is harmless.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

type BoxError = Box<dyn std::error::Error>;

/// Sends a change of the settings, as the Settings page would.
fn change_settings(config: &AppConfig, cx: &mut gpui_kit::App) {
    send(
        Request::ChangeSettings(Box::new(config.settings.clone())),
        cx,
    );
}

fn change_profiles(config: &AppConfig, cx: &mut gpui_kit::App) {
    send(
        Request::ChangeProfiles(Box::new(config.profiles.clone())),
        cx,
    );
    let curves = config.shared_fans.curves().to_vec();
    send(Request::ChangeCurves(curves), cx);
}

const INTERVAL: Duration = Duration::from_secs(5);

#[gpui_kit::test]
fn the_interval_from_the_file_is_held_within_limits(cx: &mut TestAppContext) {
    let backend = start(None, cx);
    let ask = |milliseconds: u32, cx: &mut TestAppContext| {
        let mut config = AppConfig::default();
        let interval = milliseconds.try_into().unwrap_or_default();
        config.settings.monitoring.polling_interval = interval;
        cx.update(|cx| change_settings(&config, cx));
        cx.run_until_parked();
        reads(&backend)
    };

    let before = ask(1, cx);
    pass(Duration::from_millis(499), cx);
    assert_eq!(reads(&backend), before);
    pass(Duration::from_millis(1), cx);
    assert_eq!(reads(&backend), before + 1);

    let before = ask(u32::MAX, cx);
    pass(Duration::from_secs(60), cx);
    assert_eq!(reads(&backend), before + 1);
}

#[gpui_kit::test]
fn reads_at_the_interval_and_keeps_the_last_reading_on_failure(cx: &mut TestAppContext) {
    let backend = start(None, cx);
    assert_eq!(reads(&backend), 1);
    pass(INTERVAL, cx);
    assert_eq!(reads(&backend), 2);

    backend.fails.store(true, Ordering::SeqCst);
    pass(INTERVAL, cx);

    cx.update(|cx| {
        let service = state(cx);
        let telemetry = service.read(cx).telemetry();
        assert!(telemetry.error().is_some());
        assert!(telemetry.snapshot().is_some());
        assert!(telemetry.capabilities().is_some());
    });
}

#[gpui_kit::test]
fn a_hidden_window_pauses_readings(cx: &mut TestAppContext) {
    let backend = start(None, cx);
    let show = |visible, cx: &mut TestAppContext| {
        cx.update(|cx| {
            state(cx).update(cx, |service, cx| service.set_window_visible(visible, cx));
        });
        cx.run_until_parked();
    };

    show(false, cx);
    pass(INTERVAL * 3, cx);
    assert_eq!(reads(&backend), 1);

    // Shown again, it reads at once.
    show(true, cx);
    assert_eq!(reads(&backend), 2);
}

/// The icon next to the clock shows what is read, but each read starts the
/// vendor tool, so there are fewer of them.
#[gpui_kit::test]
fn a_window_hidden_behind_the_icon_reads_at_most_every_ten_seconds(cx: &mut TestAppContext) {
    let backend = start(None, cx);
    let show = |visible, cx: &mut TestAppContext| {
        cx.update(|cx| {
            state(cx).update(cx, |service, cx| service.set_window_visible(visible, cx));
        });
        cx.run_until_parked();
    };
    cx.update(|cx| {
        state(cx).update(cx, |service, _| service.keep_reading_while_hidden());
    });
    show(false, cx);

    // The pause already under way ends first.
    pass(INTERVAL, cx);
    assert_eq!(reads(&backend), 2);
    pass(Duration::from_secs(9), cx);
    assert_eq!(reads(&backend), 2);
    pass(Duration::from_secs(1), cx);
    assert_eq!(reads(&backend), 3);

    // Shown again, it reads at once and at the usual rate.
    show(true, cx);
    assert_eq!(reads(&backend), 4);
    pass(INTERVAL, cx);
    assert_eq!(reads(&backend), 5);
}

/// Or the mark and the hover text would go blank between hidden readings.
#[gpui_kit::test]
fn a_hidden_reading_grows_old_after_three_of_the_longer_pauses(cx: &mut TestAppContext) {
    let _backend = start(None, cx);
    let limit = |cx: &mut TestAppContext| cx.update(|cx| state(cx).read(cx).old_limit().as_secs());
    let shown = limit(cx);

    cx.update(|cx| {
        state(cx).update(cx, |service, cx| service.set_window_visible(false, cx));
    });

    assert_eq!((shown, limit(cx)), (15, 30));
}

#[gpui_kit::test]
fn nothing_is_read_while_monitoring_is_off(cx: &mut TestAppContext) {
    let backend = start(None, cx);
    let mut off = AppConfig::default();
    off.settings.monitoring.enabled = false;
    cx.update(|cx| change_settings(&off, cx));
    cx.run_until_parked();

    pass(INTERVAL * 3, cx);
    cx.update(|cx| send(Request::Refresh, cx));
    cx.run_until_parked();

    assert_eq!(reads(&backend), 1);
}

#[gpui_kit::test]
fn lights_are_read_only_when_asked_and_once_at_a_time(cx: &mut TestAppContext) {
    let backend = start(None, cx);
    let lighting_reads = || backend.lighting_reads.load(Ordering::SeqCst);
    pass(Duration::from_secs(120), cx);
    assert_eq!(lighting_reads(), 0);

    cx.update(|cx| {
        send(Request::ReadLighting, cx);
        send(Request::ReadLighting, cx);
        assert!(state(cx).read(cx).lighting().loading());
    });
    cx.run_until_parked();

    assert_eq!(lighting_reads(), 1);
    let read = cx.update(|cx| state(cx).read(cx).lighting().inventory().cloned());
    assert!(read.is_some());

    backend.fails.store(true, Ordering::SeqCst);
    cx.update(|cx| send(Request::ReadLighting, cx));
    cx.run_until_parked();

    cx.update(|cx| {
        let lighting = state(cx);
        let lighting = lighting.read(cx).lighting();
        assert!(!lighting.loading() && lighting.error().is_some());
        assert_eq!(lighting.inventory().cloned(), read);
    });
}
