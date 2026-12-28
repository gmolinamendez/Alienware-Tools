use alien_core::{CurvePoint, FanCurve, FanRole};

use std::path::PathBuf;

use alien_backend::{MockBackend, ReadBackend as _};
use alien_core::{AppConfig, FanSettings};
use alien_store::Store;
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::*;
use crate::pages::fans::draft::Command;
use crate::service::Phase;

/// Longer than the service waits before it saves.
const AUTOSAVE_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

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

    assert!(problems.is_empty());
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
    let gone = saved(1, 0, "Ambient", usable());
    let no_fan = saved(7, 0, "CPU", usable());
    let entries = [damaged, gone, no_fan];
    let mut draft = Draft::default();

    let problems = draft.restore(&entries, &fans(), &sensors(&["CPU"]));

    assert_eq!(problems.len(), 3);
    assert!(
        problems
            .iter()
            .any(|problem| problem.line.contains("damaged"))
    );
    assert!(
        problems
            .iter()
            .all(|problem| draft.still_stands(problem, &sensors(&["CPU"])))
    );
    assert!(
        draft.saved(&sensors(&["CPU"])).is_empty(),
        "it can be applied"
    );
    let [damaged, gone, no_fan] = entries;
    assert_eq!(draft.to_keep(&sensors(&["CPU"])), [damaged, no_fan, gone]);
}

#[test]
fn a_new_curve_replaces_the_kept_one_of_its_place() {
    let damaged = saved(0, 0, "CPU", CurveData::check(vec![(0, 0)]));
    let mut draft = Draft::default();
    let problems = draft.restore(&[damaged], &fans(), &sensors(&["CPU"]));

    draft.set_active(0, true);

    assert!(
        problems
            .iter()
            .all(|problem| !draft.still_stands(problem, &sensors(&["CPU"])))
    );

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

#[test]
fn a_curve_follows_its_sensor_to_another_place() {
    let entry = saved(0, 0, "GPU", usable());
    let mut draft = Draft::default();
    let now = sensors(&["CPU", "GPU"]);

    let problems = draft.restore(std::slice::from_ref(&entry), &fans(), &now);

    assert!(problems.is_empty());
    assert_eq!(draft.to_keep(&now), [saved(0, 1, "GPU", usable())]);
    // The sensor now in the old place gets a curve of its own.
    draft.set_active(0, true);
    assert_eq!(draft.to_keep(&now).len(), 2);
}

#[test]
fn a_kept_curve_is_not_lost_to_another_sensor_in_its_place() {
    let gone = saved(0, 0, "Ambient", usable());
    let mut draft = Draft::default();
    let now = sensors(&["CPU"]);
    draft.restore(std::slice::from_ref(&gone), &fans(), &now);

    draft.set_active(0, true);

    let curves = draft.to_keep(&now);
    assert_eq!(curves.len(), 2);
    assert_eq!(curves[1], saved(0, 1, "Ambient", usable()));
}

#[test]
fn drawing_a_damaged_curve_again_where_its_sensor_went_ends_the_notice() {
    let damaged = saved(0, 0, "GPU", CurveData::check(vec![(0, 0)]));
    let mut draft = Draft::default();
    let now = sensors(&["CPU", "GPU"]);
    let problems = draft.restore(&[damaged], &fans(), &now);

    draft.set_active(1, true);

    assert!(
        problems
            .iter()
            .all(|problem| !draft.still_stands(problem, &now))
    );
    assert_eq!(draft.to_keep(&now).len(), 1);
}

/// A settings folder of one test, removed with it.
struct Folder(PathBuf);

impl Folder {
    /// Saves a file holding these curves, then `change`s its text.
    fn with(
        name: &str,
        curves: Vec<SavedCurve>,
        change: impl Fn(String) -> String,
    ) -> std::io::Result<Self> {
        let folder = format!("alien-curves-{}-{name}", std::process::id());
        let folder = Self(std::env::temp_dir().join(folder));
        std::fs::create_dir_all(&folder.0)?;
        let config = AppConfig {
            shared_fans: FanSettings::new(None, curves).unwrap_or_default(),
            ..AppConfig::default()
        };
        let store = Store::new(&folder.0);
        store.save(&config).map_err(std::io::Error::other)?;
        let text = std::fs::read_to_string(store.path())?;
        std::fs::write(store.path(), change(text))?;
        Ok(folder)
    }

    fn curves(&self) -> Vec<SavedCurve> {
        let config = Store::new(&self.0).load().ok().flatten();
        config.map_or_else(Vec::new, |config| config.shared_fans.curves().to_vec())
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // A leftover temporary folder is harmless.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The page as after starting the app over that folder.
fn started<'a>(
    folder: &Folder,
    cx: &'a mut TestAppContext,
) -> (Entity<Page>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init(cx);
        crate::service::init(Some(Store::new(&folder.0)), cx);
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
    (page, cx)
}

/// The name of the first sensor the mock machine reports.
fn mock_sensor() -> String {
    let snapshot = MockBackend::default().thermal_snapshot();
    snapshot
        .map(|snapshot| snapshot.temperatures[0].name.clone())
        .unwrap_or_default()
}

#[gpui_kit::test]
fn the_page_opens_with_the_saved_curve_and_starts_nothing(cx: &mut TestAppContext) {
    let entry = saved(0, 0, &mock_sensor(), usable());
    let folder = Folder::with("opens", vec![entry.clone()], |text| text);
    let Ok(folder) = folder else {
        panic!("no folder");
    };

    let (page, cx) = started(&folder, cx);

    page.read_with(cx, |page, cx| {
        assert!(page.not_restored.is_empty());
        assert_eq!(page.draft.to_keep(&[]), [entry]);
        let service = crate::service::state(cx);
        let control = service.read(cx).control();
        assert_eq!(control.phase(), Phase::Off);
        assert!(!control.in_flight() && control.last_write().is_none());
    });
}

#[gpui_kit::test]
fn an_edit_is_saved_and_a_damaged_curve_is_told_and_kept(cx: &mut TestAppContext) {
    let damaged = saved(1, 0, &mock_sensor(), CurveData::check(vec![(0, 0)]));
    let folder = Folder::with("edit", vec![damaged.clone()], |text| {
        // One entry more, which cannot be read at all.
        text.replace("\"curves\": [", "\"curves\": [7,")
    });
    let Ok(folder) = folder else {
        panic!("no folder");
    };
    let (page, cx) = started(&folder, cx);
    page.read_with(cx, |page, _| assert_eq!(page.not_restored.len(), 2));
    // Custom is closed, and it is said all the same.
    assert!(cx.debug_bounds("curves-not-restored").is_some());

    page.update_in(cx, |page, window, cx| {
        page.draft.set_active(0, true);
        let result = page.draft.add(CurvePoint::new(60, 25));
        page.after_edit(result, window, cx);
    });
    cx.run_until_parked();
    cx.executor().advance_clock(AUTOSAVE_WAIT);
    cx.run_until_parked();

    let curves = folder.curves();
    assert_eq!(curves.len(), 2, "{curves:?}");
    assert_eq!(curves[0].curve.points(), [(0, 0), (60, 25), (100, 100)]);
    assert_eq!(curves[1], damaged);
}
