use alien_core::{CurvePoint, FanCurve, FanRole};

use alien_backend::{MockBackend, ReadBackend as _};
use alien_core::{AppConfig, FanSettings};
use alien_store::Store;
use gpui_kit::{Entity, TestAppContext};

use super::*;
use crate::pages::fans::draft::Command;
use crate::service::Phase;

fn fans() -> Vec<FanReading> {
    (0..2)
        .map(|index| FanReading {
            index,
            role: FanRole::Cpu,
            rpm: None,
            max_rpm: None,
            boost: None,
            raw_boost: None,
        })
        .collect()
}

fn sensors(names: &[&str]) -> Vec<TemperatureReading> {
    names
        .iter()
        .map(|name| TemperatureReading {
            name: (*name).to_string(),
            temperature: None,
        })
        .collect()
}

fn saved(fan: usize, sensor: usize, name: &str, data: CurveData) -> SavedCurve {
    SavedCurve {
        fan,
        sensor,
        sensor_name: name.to_string(),
        curve: data,
    }
}

fn usable() -> CurveData {
    CurveData::check(vec![(0, 10), (60, 40), (100, 90)])
}

#[test]
fn a_saved_curve_comes_back_and_is_saved_again() {
    let entry = saved(0, 1, "GPU", usable());
    let mut draft = Draft::default();

    let problems = draft.restore(
        std::slice::from_ref(&entry),
        &fans(),
        &sensors(&["CPU", "GPU"]),
    );

    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(draft.sensor, Some(1));
    assert_eq!(
        draft.to_keep(&sensors(&["CPU", "GPU"])),
        std::slice::from_ref(&entry)
    );
    // A reading that lacks the sensor for a moment does not drop the curve.
    assert_eq!(draft.to_keep(&[]), [entry]);
}

#[test]
fn what_cannot_be_put_back_is_named_and_kept() {
    let damaged = saved(0, 0, "CPU", CurveData::check(vec![(0, 0), (100, 101)]));
    let moved = saved(1, 0, "Ambient", usable());
    let no_fan = saved(7, 0, "CPU", usable());
    let entries = [damaged, moved, no_fan];
    let mut draft = Draft::default();

    let problems = draft.restore(&entries, &fans(), &sensors(&["CPU"]));

    assert_eq!(problems.len(), 3);
    assert!(problems.iter().any(|line| line.contains("damaged")));
    assert!(
        draft.saved(&sensors(&["CPU"])).is_empty(),
        "it can be applied"
    );
    assert_eq!(draft.to_keep(&sensors(&["CPU"])), entries);
}

#[test]
fn a_new_curve_replaces_the_kept_one_of_its_place() {
    let damaged = saved(0, 0, "CPU", CurveData::check(vec![(0, 0)]));
    let mut draft = Draft::default();
    draft.restore(&[damaged], &fans(), &sensors(&["CPU"]));

    draft.set_active(0, true);

    let expected = saved(0, 0, "CPU", CurveData::Usable(FanCurve::default()));
    assert_eq!(draft.to_keep(&sensors(&["CPU"])), [expected]);
}

#[test]
fn a_switched_off_curve_is_not_saved_and_discard_returns_to_the_saved_one() {
    let entry = saved(0, 0, "CPU", usable());
    let mut draft = Draft::default();
    draft.restore(std::slice::from_ref(&entry), &fans(), &sensors(&["CPU"]));

    assert_eq!(draft.add(CurvePoint::new(30, 20)), Ok(()));
    draft.discard();
    assert_eq!(draft.to_keep(&sensors(&["CPU"])), [entry]);
    assert!(draft.run(Command::Undo).is_err(), "the history survived");

    draft.set_active(0, false);
    assert!(draft.to_keep(&sensors(&["CPU"])).is_empty());
}

/// A page over a settings folder, as after starting the app.
fn started(folder: &std::path::Path, cx: &mut TestAppContext) -> Entity<Page> {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init(cx);
        crate::service::init(Some(Store::new(folder)), cx);
    });
    let mut page = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| Page::new(window, cx));
        page = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let Some(page) = page else {
        panic!("no page");
    };
    page
}

#[gpui_kit::test]
fn the_page_opens_with_the_saved_curve_and_starts_nothing(cx: &mut TestAppContext) {
    let folder = std::env::temp_dir().join(format!("alien-curves-{}", std::process::id()));
    let sensor = MockBackend::default()
        .thermal_snapshot()
        .map(|snapshot| snapshot.temperatures[0].name.clone())
        .unwrap_or_default();
    let entry = saved(0, 0, &sensor, usable());
    let config = AppConfig {
        shared_fans: FanSettings::new(None, vec![entry.clone()]).unwrap_or_default(),
        ..AppConfig::default()
    };
    assert!(std::fs::create_dir_all(&folder).is_ok());
    assert!(Store::new(&folder).save(&config).is_ok());

    let page = started(&folder, cx);

    page.read_with(cx, |page, cx| {
        assert!(page.not_restored.is_empty(), "{:?}", page.not_restored);
        assert_eq!(page.draft.to_keep(&[]), [entry]);
        let service = crate::service::state(cx);
        let control = service.read(cx).control();
        assert_eq!(control.phase(), Phase::Off);
        assert!(!control.in_flight() && control.last_write().is_none());
    });
    let _ = std::fs::remove_dir_all(&folder);
}
