//! Full Gaming against the mock.

use std::sync::{Arc, Mutex, PoisonError};

use alien_backend::{MockBackend, ReadBackend};
use alien_core::{
    AppConfig, CoolingChoice, CpuBoostMode, FanSettings, PowerMode, Profile, Profiles,
};

use gpui_kit::AppContext as _;

use super::config::passes;
use super::control::{Mock, ask, curves, curves_confirmed, mode, read, until};
use super::*;
use crate::choice_panel::{ChoicePanel, Custom, apply_now};
use crate::components::simple_choices::SimpleChoice;
use crate::pages::PageId;
use crate::service::{Control, FullGaming, PartResult, Setting, WriteOutcome};
use crate::tray::attention::Attention;

const ENABLED: u32 = 1;
const AGGRESSIVE: u32 = 2;
const QUIET: Option<u8> = Some(163);
const G_MODE: Option<u8> = Some(PowerMode::G_MODE_RAW);

/// Control on, with a data folder for the boost record, and both boost modes
/// at Enabled, so that a change shows.
fn rig(cx: &mut TestAppContext) -> Result<(Mock, Folder), BoxError> {
    let folder = Folder::new()?;
    let backend = Arc::new(MockBackend::default());
    let shared = backend.clone();
    cx.update(|cx| {
        crate::backend::init_with_writer(shared, cx);
        crate::service::init(Some(folder.store()), cx);
    });
    cx.run_until_parked();
    cx.update(crate::service::single_copy_held);
    ask(Request::EnableControl, cx);
    ask(Request::ApplyPowerMode { index: 1 }, cx);
    ask(boost_to(CpuBoostMode::Enabled), cx);
    Ok((backend, folder))
}

fn boost_to(value: CpuBoostMode) -> Request {
    Request::ApplyCpuBoost {
        plugged_in: value,
        on_battery: value,
    }
}

/// The plugged-in and the battery value.
fn boost(backend: &MockBackend) -> Result<(u32, u32), BoxError> {
    let boost = backend.cpu_boost()?;
    Ok((boost.plugged_in, boost.on_battery))
}

fn last(cx: &mut TestAppContext) -> Option<FullGaming> {
    cx.update(|cx| state(cx).read(cx).last_full_gaming().cloned())
}

fn done(curves: PartResult) -> FullGaming {
    FullGaming {
        curves,
        cpu_boost: PartResult::Done,
        g_mode: PartResult::Done,
    }
}

#[gpui_kit::test]
fn it_is_on_until_another_card_leaves_it(cx: &mut TestAppContext) {
    passes(card_case(cx));
}

fn card_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let (backend, _folder) = rig(cx)?;

    ask(Request::ApplyFullGaming, cx);

    assert_eq!(last(cx), Some(done(PartResult::Nothing)));
    assert_eq!(mode(&backend)?, G_MODE);
    assert_eq!(boost(&backend)?, (AGGRESSIVE, ENABLED));

    ask(Request::ApplyPowerMode { index: 3 }, cx);

    assert_eq!(mode(&backend)?, QUIET);
    assert_eq!(boost(&backend)?, (ENABLED, ENABLED));
    Ok(())
}

#[gpui_kit::test]
fn a_boost_mode_changed_meanwhile_stays(cx: &mut TestAppContext) {
    passes(changed_case(cx));
}

fn changed_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let (backend, _folder) = rig(cx)?;
    ask(Request::ApplyFullGaming, cx);
    ask(boost_to(CpuBoostMode::Disabled), cx);

    ask(Request::ApplyPowerMode { index: 3 }, cx);

    assert_eq!(mode(&backend)?, QUIET);
    assert_eq!(boost(&backend)?, (0, 0));
    Ok(())
}

#[gpui_kit::test]
fn control_off_leaves_it_whatever_the_restore_setting_says(cx: &mut TestAppContext) {
    passes(control_off_case(cx));
}

fn control_off_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let (backend, _folder) = rig(cx)?;
    let mut settings = AppConfig::default().settings;
    settings.cooling.restore_previous_power_mode = false;
    ask(Request::ChangeSettings(Box::new(settings)), cx);
    ask(Request::ApplyFullGaming, cx);

    ask(Request::DisableControl, cx);

    assert_ne!(mode(&backend)?, G_MODE);
    assert_ne!(mode(&backend)?, Some(PowerMode::MANUAL_RAW));
    assert_eq!(
        boost(&backend)?.0,
        AGGRESSIVE,
        "the value from before control"
    );
    Ok(())
}

#[gpui_kit::test]
fn running_curves_end_first_and_new_ones_leave_it(cx: &mut TestAppContext) {
    passes(curves_case(cx));
}

fn curves_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let (backend, _folder) = rig(cx)?;
    let shared = curves(&backend, &[0, 1])?;
    ask(Request::ApplyCurves(shared.clone()), cx);
    until(cx, |control| {
        control.last_write().is_some_and(curves_confirmed)
    })?;

    ask(Request::ApplyFullGaming, cx);
    until(cx, |control| {
        !control.curves_running() && !control.in_flight()
    })?;

    assert_eq!(last(cx), Some(done(PartResult::Done)));
    assert_eq!(mode(&backend)?, G_MODE);

    ask(Request::ApplyCurves(shared), cx);
    until(cx, |control| {
        control.last_write().is_some_and(curves_confirmed)
    })?;

    assert_eq!(mode(&backend)?, Some(PowerMode::MANUAL_RAW));
    assert_eq!(boost(&backend)?, (ENABLED, ENABLED));
    Ok(())
}

#[gpui_kit::test]
fn a_boost_mode_that_fails_is_said_and_g_mode_still_comes_on(cx: &mut TestAppContext) {
    passes(unrecorded_case(cx));
}

fn unrecorded_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let (backend, folder) = rig(cx)?;
    // The record cannot be written, so the boost mode is not changed.
    let record = folder.0.join("cpu-boost.json");
    std::fs::remove_file(&record)?;
    std::fs::create_dir(&record)?;

    ask(Request::ApplyFullGaming, cx);

    let parts = last(cx).map(|last| (last.cpu_boost, last.g_mode));
    assert!(matches!(
        parts,
        Some((PartResult::Failed(_), PartResult::Done))
    ));
    assert_eq!(boost(&backend)?, (ENABLED, ENABLED));
    assert_eq!(mode(&backend)?, G_MODE);
    Ok(())
}

#[gpui_kit::test]
fn control_off_right_after_the_press_wins(cx: &mut TestAppContext) {
    passes(overtaken_case(cx));
}

fn overtaken_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let (backend, _folder) = rig(cx)?;

    cx.update(|cx| {
        send(Request::ApplyFullGaming, cx);
        send(Request::DisableControl, cx);
    });
    cx.run_until_parked();

    assert_ne!(mode(&backend)?, G_MODE);
    let parts = last(cx).map(|last| last.g_mode);
    assert!(matches!(parts, Some(PartResult::Failed(_))));
    assert!(!read(cx, crate::service::Control::curves_running));
    Ok(())
}

/// A profile "Play" that keeps Full Gaming.
fn keep_play(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let mut work = Profile::new("Play");
    work.fans = Some(FanSettings::default().with_cooling(Some(CoolingChoice::FullGaming)));
    let default = AppConfig::default().profiles;
    let mut list = default.list().to_vec();
    list.push(work);
    let profiles = Profiles::new(list, default.default_name().to_owned())?;
    ask(Request::ChangeProfiles(Box::new(profiles)), cx);
    Ok(())
}

#[gpui_kit::test]
fn a_profile_can_keep_it(cx: &mut TestAppContext) {
    passes(profile_case(cx));
}

fn profile_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let (backend, _folder) = rig(cx)?;
    keep_play(cx)?;

    ask(
        Request::ApplyProfile {
            name: "Play".into(),
        },
        cx,
    );

    let result = cx.update(|cx| state(cx).read(cx).last_profile_apply().cloned());
    let parts = result.map(|result| (result.fans, result.cpu_boost));
    assert_eq!(parts, Some((PartResult::Done, PartResult::Done)));
    assert_eq!(mode(&backend)?, G_MODE);
    Ok(())
}

#[gpui_kit::test]
fn asking_for_its_profile_twice_loses_nothing(cx: &mut TestAppContext) {
    passes(twice_case(cx));
}

fn twice_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let (backend, _folder) = rig(cx)?;
    keep_play(cx)?;

    cx.update(|cx| {
        send(
            Request::ApplyProfile {
                name: "Play".into(),
            },
            cx,
        );
        send(
            Request::ApplyProfile {
                name: "Play".into(),
            },
            cx,
        );
    });
    cx.run_until_parked();

    let result = cx.update(|cx| state(cx).read(cx).last_profile_apply().cloned());
    assert_eq!(result.map(|result| result.fans), Some(PartResult::Done));
    assert_eq!(mode(&backend)?, G_MODE);
    Ok(())
}

/// Whether the latest boost mode record says it failed.
fn boost_failed(cx: &mut TestAppContext) -> bool {
    read(cx, |control: &Control| {
        let write = control.last_write_of(Setting::CpuBoost);
        write.is_some_and(|write| !matches!(write.outcome, WriteOutcome::Confirmed))
    })
}

/// Full Gaming on and then left while its record cannot be read, so the boost
/// mode stays. Returns the record, to put it back.
fn leave_with_a_boost_left(cx: &mut TestAppContext, folder: &Folder) -> Result<Vec<u8>, BoxError> {
    ask(Request::ApplyFullGaming, cx);
    let record = folder.0.join("cpu-boost.json");
    let kept = std::fs::read(&record)?;
    std::fs::remove_file(&record)?;
    std::fs::create_dir(&record)?;
    ask(Request::ApplyPowerMode { index: 3 }, cx);
    assert!(boost_failed(cx));
    Ok(kept)
}

#[gpui_kit::test]
fn a_new_action_forgets_an_earlier_boost_failure(cx: &mut TestAppContext) {
    passes(forgotten_case(cx));
}

fn forgotten_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let (_backend, folder) = rig(cx)?;
    leave_with_a_boost_left(cx, &folder)?;

    ask(Request::ForgetLastWrite, cx);

    assert!(!boost_failed(cx));
    Ok(())
}

#[gpui_kit::test]
fn a_boost_mode_put_back_later_replaces_the_failure(cx: &mut TestAppContext) {
    passes(replaced_case(cx));
}

fn replaced_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let (backend, folder) = rig(cx)?;
    let kept = leave_with_a_boost_left(cx, &folder)?;
    let record = folder.0.join("cpu-boost.json");
    std::fs::remove_dir(&record)?;
    std::fs::write(&record, kept)?;
    ask(Request::ApplyFullGaming, cx);

    ask(Request::ApplyPowerMode { index: 3 }, cx);

    assert_eq!(boost(&backend)?, (ENABLED, ENABLED));
    assert!(!boost_failed(cx));
    Ok(())
}

#[gpui_kit::test]
fn control_off_that_puts_the_boost_back_forgets_the_failure(cx: &mut TestAppContext) {
    passes(restored_case(cx));
}

fn restored_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let (backend, folder) = rig(cx)?;
    let kept = leave_with_a_boost_left(cx, &folder)?;
    let record = folder.0.join("cpu-boost.json");
    std::fs::remove_dir(&record)?;
    std::fs::write(&record, kept)?;

    ask(Request::DisableControl, cx);

    assert_eq!(
        read(cx, |control| control.disable_result().map(Result::is_ok)),
        Some(true)
    );
    assert_eq!(
        boost(&backend)?.0,
        AGGRESSIVE,
        "the value from before control"
    );
    assert!(!boost_failed(cx));
    Ok(())
}

/// How often a hidden window would be brought up from here on. No choice was
/// made from the menu: the failure alone has to do it.
fn brought_up_on(mut attention: Attention, cx: &mut TestAppContext) -> Arc<Mutex<Vec<PageId>>> {
    let pages = Arc::new(Mutex::new(Vec::new()));
    let seen = pages.clone();
    cx.update(|cx| {
        cx.observe(&state(cx), move |service, cx| {
            if let Some(page) = attention.needed(service.read(cx)) {
                seen.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(page);
            }
        })
        .detach();
    });
    pages
}

fn listed(pages: &Mutex<Vec<PageId>>) -> Vec<PageId> {
    pages.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// Every boost mode write fails from here on: its record cannot be saved.
fn break_the_boost_record(folder: &Folder) -> Result<(), BoxError> {
    let record = folder.0.join("cpu-boost.json");
    if record.is_file() {
        std::fs::remove_file(&record)?;
    }
    std::fs::create_dir(&record)?;
    Ok(())
}

#[gpui_kit::test]
fn a_boost_mode_not_put_back_brings_the_window_up_once(cx: &mut TestAppContext) {
    passes(put_back_case(cx));
}

fn put_back_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let (_backend, folder) = rig(cx)?;
    ask(Request::ApplyFullGaming, cx);
    break_the_boost_record(&folder)?;
    let pages = brought_up_on(Attention::default(), cx);

    ask(Request::ApplyPowerMode { index: 3 }, cx);
    ask(Request::Refresh, cx);

    assert_eq!(listed(&pages), [PageId::Fans]);
    Ok(())
}

#[gpui_kit::test]
fn a_full_gaming_boost_that_fails_brings_the_window_up_each_time(cx: &mut TestAppContext) {
    passes(turned_on_case(cx));
}

fn turned_on_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let (_backend, folder) = rig(cx)?;
    break_the_boost_record(&folder)?;
    let pages = brought_up_on(Attention::default(), cx);

    ask(Request::ApplyFullGaming, cx);
    ask(Request::Refresh, cx);
    assert_eq!(listed(&pages), [PageId::Overview]);

    // A new press that fails again is a new failure.
    ask(Request::ForgetLastWrite, cx);
    ask(Request::ApplyFullGaming, cx);
    assert_eq!(listed(&pages), [PageId::Overview, PageId::Overview]);
    Ok(())
}

#[gpui_kit::test]
fn a_menu_choice_with_a_failed_boost_brings_the_window_up_once(cx: &mut TestAppContext) {
    passes(menu_boost_case(cx));
}

fn menu_boost_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let (_backend, folder) = rig(cx)?;
    break_the_boost_record(&folder)?;
    let mut attention = Attention::default();
    attention.chose();
    let pages = brought_up_on(attention, cx);

    ask(Request::ApplyFullGaming, cx);
    ask(Request::Refresh, cx);

    assert_eq!(listed(&pages), [PageId::Overview]);
    Ok(())
}

#[gpui_kit::test]
fn a_confirmed_write_keeps_the_window_hidden(cx: &mut TestAppContext) {
    passes(confirmed_case(cx));
}

fn confirmed_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let (_backend, _folder) = rig(cx)?;
    let mut attention = Attention::default();
    attention.chose();
    let pages = brought_up_on(attention, cx);

    ask(Request::ApplyFullGaming, cx);
    ask(Request::ApplyPowerMode { index: 3 }, cx);
    ask(Request::Refresh, cx);

    assert!(!boost_failed(cx));
    assert_eq!(listed(&pages), []);
    Ok(())
}

#[gpui_kit::test]
fn a_profile_whose_boost_fails_brings_the_window_up_on_profiles(cx: &mut TestAppContext) {
    passes(profile_boost_case(cx));
}

fn profile_boost_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let (_backend, folder) = rig(cx)?;
    let mut work = Profile::new("Work");
    work.fans = Some(FanSettings::default().with_cooling(Some(CoolingChoice::FullGaming)));
    let default = AppConfig::default().profiles;
    let mut list = default.list().to_vec();
    list.push(work);
    let profiles = Profiles::new(list, default.default_name().to_owned())?;
    ask(Request::ChangeProfiles(Box::new(profiles)), cx);
    break_the_boost_record(&folder)?;
    let pages = brought_up_on(Attention::default(), cx);

    ask(
        Request::ApplyProfile {
            name: "Work".into(),
        },
        cx,
    );
    ask(Request::Refresh, cx);

    assert_eq!(listed(&pages), [PageId::Profiles]);
    Ok(())
}

#[gpui_kit::test]
fn the_cards_say_that_the_boost_of_a_press_failed(cx: &mut TestAppContext) {
    passes(said_case(cx));
}

fn said_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let (_backend, folder) = rig(cx)?;
    break_the_boost_record(&folder)?;
    let panel = cx.update(|cx| cx.new(|cx| ChoicePanel::new(Custom::OnFans, cx)));

    cx.update(|cx| apply_now(SimpleChoice::FullGaming, cx));
    cx.run_until_parked();

    let said = cx.update(|cx| panel.read(cx).result_below_cards(cx));
    assert!(
        said.as_ref()
            .is_some_and(|(text, confirmed)| text.contains("CPU boost failed") && !confirmed),
        "{said:?}"
    );
    Ok(())
}
