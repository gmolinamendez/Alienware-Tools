use std::sync::Arc;

use alien_backend::{MockBackend, MockScenario};
use alien_core::{AppConfig, Profile, ProfileLights};
use alien_store::Store;
use gpui_kit::AppContext as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::{Bounds, Entity, Pixels, TestAppContext, VisualTestContext, px, size};

use super::choice::marked;
use super::edit;
use super::hardware::Hardware;
use super::menus::stored as stored_mode;
use super::{Page, Source};
use crate::components::simple_choices::SimpleChoice;
use crate::service::{self, PartResult, Request};

/// The library, the theme and a service that saves nowhere unless given a
/// store.
fn start(store: Option<Store>, cx: &mut gpui_kit::App) {
    gpui_kit::init(cx);
    crate::theme::init(cx);
    crate::backend::init(cx);
    service::init(store, cx);
}

/// Puts the sample profiles in the service, as if the file held them.
fn load_sample(cx: &mut gpui_kit::App) {
    let config = super::sample::config();
    service::send(Request::ChangeProfiles(Box::new(config.profiles)), cx);
    let curves = config.shared_fans.curves().to_vec();
    service::send(Request::ChangeCurves(curves), cx);
}

fn page(cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
    cx.update(|cx| {
        start(None, cx);
        load_sample(cx);
    });
    let (page, cx) = cx.add_window_view(Page::new);
    cx.run_until_parked();
    (page, cx)
}

#[gpui_kit::test]
fn a_typed_name_renames_and_a_taken_one_is_refused(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    let mut type_name = |text: &'static str, page: &Entity<Page>| {
        page.update_in(cx, |page, window, cx| {
            page.name
                .update(cx, |input, cx| input.set_value(text, window, cx));
            page.rename(window, cx);
        });
    };

    type_name("Everyday", &page);
    type_name("Gaming", &page);

    page.update(cx, |page, _| {
        assert_eq!(page.selected, "Everyday");
        assert!(page.notice.is_some());
    });
}

#[gpui_kit::test]
fn a_typed_name_is_applied_when_the_field_loses_focus(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    page.update_in(cx, |page, window, cx| {
        window.activate_window();
        page.name.update(cx, |input, cx| {
            input.focus(window, cx);
            input.set_value("Silent", window, cx);
        });
    });
    cx.run_until_parked();

    cx.update(|window, cx| window.blur(cx));
    cx.run_until_parked();

    cx.update(|_, cx| {
        let service = service::state(cx);
        let config = service.read(cx).config().config();
        assert!(config.profiles.list().iter().any(|p| p.name == "Silent"));
    });
}

#[gpui_kit::test]
fn a_half_typed_name_is_unsaved_but_not_applied_when_the_window_is_left(cx: &mut TestAppContext) {
    // Without the sample profiles, so that only the typed name is unsaved.
    cx.update(|cx| start(None, cx));
    cx.run_until_parked();
    let (page, cx) = cx.add_window_view(Page::new);
    cx.run_until_parked();
    page.update_in(cx, |page, window, cx| {
        window.activate_window();
        page.name.update(cx, |input, cx| {
            input.focus(window, cx);
            input.set_value("", window, cx);
        });
    });
    cx.run_until_parked();
    cx.simulate_input("Sil");

    cx.deactivate_window();
    cx.run_until_parked();

    cx.update(|_, cx| {
        let service = service::state(cx);
        let config = service.read(cx).config();
        assert!(config.unsaved());
        assert!(
            !config
                .config()
                .profiles
                .list()
                .iter()
                .any(|p| p.name == "Sil")
        );
    });
    page.update_in(cx, |page, window, cx| {
        page.select("Default".into(), window, cx);
    });
    cx.run_until_parked();
    cx.update(|_, cx| assert!(!service::state(cx).read(cx).config().unsaved()));
}

#[gpui_kit::test]
fn a_change_reaches_the_service_and_save_writes_it(cx: &mut TestAppContext) {
    let folder = std::env::temp_dir().join(format!("alien-profiles-{}", std::process::id()));
    assert!(std::fs::create_dir_all(&folder).is_ok());
    cx.executor().allow_parking();
    cx.update(|cx| start(Some(Store::new(folder.clone())), cx));
    cx.run_until_parked();
    let (page, cx) = cx.add_window_view(Page::new);
    cx.run_until_parked();
    let unsaved = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| service::state(cx).read(cx).config().unsaved())
    };

    page.update_in(cx, |page, window, cx| page.add_profile(window, cx));
    cx.run_until_parked();
    assert!(unsaved(cx));

    // A name still in the field is saved too, and a taken one stops the save.
    let save_as = |name: &'static str, cx: &mut VisualTestContext| {
        page.update_in(cx, |page, window, cx| {
            page.name
                .update(cx, |input, cx| input.set_value(name, window, cx));
            page.save(window, cx);
        });
        cx.run_until_parked();
    };
    save_as("Default", cx);
    assert!(unsaved(cx));
    save_as("Quiet nights", cx);
    cx.run_until_parked();
    assert!(!unsaved(cx));
    let written = Store::new(folder.clone()).load().ok().flatten();
    let names = written.map(|config| {
        let list = config.profiles.list();
        list.iter().map(|profile| profile.name.clone()).collect()
    });
    let expected: Vec<String> = vec!["Default".into(), "Quiet nights".into()];
    assert_eq!(names, Some(expected));
    let _ = std::fs::remove_dir_all(folder);
}

#[cfg(windows)]
#[gpui_kit::test]
fn a_failed_save_keeps_the_changes(cx: &mut TestAppContext) {
    use std::os::windows::fs::OpenOptionsExt as _;

    let folder = std::env::temp_dir().join(format!("alien-held-{}", std::process::id()));
    assert!(std::fs::create_dir_all(&folder).is_ok());
    let store = Store::new(folder.clone());
    assert!(store.save(&AppConfig::default()).is_ok());
    cx.executor().allow_parking();
    cx.update(|cx| start(Some(Store::new(folder.clone())), cx));
    cx.run_until_parked();
    let (page, cx) = cx.add_window_view(Page::new);
    cx.run_until_parked();
    // Others may read the file, but not replace it.
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0x1)
        .open(folder.join("settings.json"));
    assert!(held.is_ok());

    page.update_in(cx, |page, window, cx| {
        page.add_profile(window, cx);
        page.save(window, cx);
    });
    cx.run_until_parked();

    cx.update(|_, cx| {
        let service = service::state(cx);
        let config = service.read(cx).config();
        assert!(config.unsaved() && config.save_problem().is_some());
    });
    page.update(cx, |page, _| {
        assert_eq!(page.profiles().map(|p| p.list().len()), Some(2));
    });
    drop(held);
    let _ = std::fs::remove_dir_all(folder);
}

#[gpui_kit::test]
fn a_file_that_cannot_be_used_shows_no_profiles(cx: &mut TestAppContext) {
    let folder = std::env::temp_dir().join(format!("alien-damaged-{}", std::process::id()));
    assert!(std::fs::create_dir_all(&folder).is_ok());
    assert!(std::fs::write(folder.join("settings.json"), "not json").is_ok());
    cx.executor().allow_parking();
    cx.update(|cx| start(Some(Store::new(folder.clone())), cx));
    cx.run_until_parked();
    let (page, cx) = cx.add_window_view(Page::new);
    cx.run_until_parked();

    page.update(cx, |page, _| {
        assert!(matches!(page.source, Source::Failed(_)));
        assert!(page.profile().is_none());
    });
    let _ = std::fs::remove_dir_all(folder);
}

#[gpui_kit::test]
fn a_name_refused_on_save_is_explained_in_the_save_bar(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    page.update_in(cx, |page, window, cx| page.add_profile(window, cx));
    cx.run_until_parked();

    page.update_in(cx, |page, window, cx| {
        page.name
            .update(cx, |input, cx| input.set_value("Default", window, cx));
        page.save(window, cx);
        assert_eq!(Some(page.save_bar_text()), page.notice);
    });
}

#[gpui_kit::test]
fn a_file_that_becomes_unusable_leaves_no_save_button(cx: &mut TestAppContext) {
    let folder = std::env::temp_dir().join(format!("alien-spoiled-{}", std::process::id()));
    assert!(std::fs::create_dir_all(&folder).is_ok());
    assert!(
        Store::new(folder.clone())
            .save(&AppConfig::default())
            .is_ok()
    );
    cx.executor().allow_parking();
    cx.update(|cx| start(Some(Store::new(folder.clone())), cx));
    cx.run_until_parked();
    let (page, cx) = cx.add_window_view(Page::new);
    cx.run_until_parked();
    page.update_in(cx, |page, window, cx| page.add_profile(window, cx));
    cx.run_until_parked();
    page.update(cx, |page, cx| assert!(page.save_bar(cx).is_some()));
    assert!(std::fs::write(folder.join("settings.json"), "not json").is_ok());

    page.update_in(cx, |page, window, cx| page.save(window, cx));
    cx.run_until_parked();

    page.update(cx, |page, cx| assert!(page.save_bar(cx).is_none()));
    let _ = std::fs::remove_dir_all(folder);
}

#[gpui_kit::test]
fn missing_hardware_only_gives_a_reason_for_its_own_side(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        let backend = Arc::new(MockBackend::new(MockScenario::NoFanDevice));
        crate::backend::init_with(backend, cx);
        service::init(None, cx);
    });
    cx.run_until_parked();

    cx.update(|cx| {
        let hardware = Hardware::from_service(service::state(cx).read(cx));
        assert!(hardware.fans.is_some() && hardware.lights.is_none());
        assert!(hardware.fan_names.is_empty());
    });
}

/// What the shown profile keeps: its choice, plugged-in mode and curve count.
fn kept(page: &Page) -> (Option<SimpleChoice>, Option<u16>, usize) {
    let Some(profile) = page.profile() else {
        panic!("no profile");
    };
    let fans = profile.fans.as_ref();
    (
        marked(fans),
        stored_mode(profile),
        fans.map_or(0, |fans| fans.curves().len()),
    )
}

#[gpui_kit::test]
fn a_card_is_kept_and_takes_nothing_away(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    page.update_in(cx, |page, window, cx| {
        page.select("Gaming".into(), window, cx);
        assert_eq!(kept(page), (Some(SimpleChoice::Custom), Some(160), 2));
        assert!(page.custom_open);

        page.pick_choice(SimpleChoice::Quiet, cx);
        assert_eq!(kept(page), (Some(SimpleChoice::Quiet), Some(163), 2));
        assert!(!page.custom_open);
        let battery = page.profile().and_then(|profile| profile.fans.as_ref());
        let battery = battery.and_then(|fans| fans.power_modes()?.battery);
        assert_eq!(battery, Some(163));

        page.pick_choice(SimpleChoice::MaximumFans, cx);
        assert_eq!(kept(page), (Some(SimpleChoice::MaximumFans), Some(163), 2));
    });
}

#[gpui_kit::test]
fn custom_opens_its_settings_and_keeps_the_choice_when_a_mode_changes(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    page.update(cx, |page, cx| {
        assert_eq!(kept(page), (None, None, 0));

        page.pick_choice(SimpleChoice::Custom, cx);
        assert!(page.custom_open);
        page.pick_mode(Some(161), cx);
        assert_eq!(kept(page), (Some(SimpleChoice::Custom), Some(161), 0));

        page.pick_choice(SimpleChoice::Custom, cx);
        assert!(!page.custom_open);
        assert_eq!(kept(page), (Some(SimpleChoice::Custom), Some(161), 0));
    });
}

#[gpui_kit::test]
fn a_closed_custom_stays_closed_while_the_profile_is_edited(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    page.update_in(cx, |page, window, cx| {
        page.select("Gaming".into(), window, cx);
        page.pick_choice(SimpleChoice::Custom, cx);
        assert!(!page.custom_open);
        page.change(|profile| profile.priority = false, cx);
    });
    cx.run_until_parked();
    page.update(cx, |page, _| assert!(!page.custom_open));

    // A change from elsewhere, as after closing applies a typed name.
    cx.update(|_, cx| {
        let mut config = super::sample::config();
        config.profiles = edit::update(&config.profiles, "Gaming", |profile| {
            profile.dim_lights = true;
        })
        .unwrap_or_else(|error| panic!("{error}"));
        service::send(Request::ChangeProfiles(Box::new(config.profiles)), cx);
    });
    cx.run_until_parked();
    page.update(cx, |page, _| assert!(!page.custom_open));

    page.update_in(cx, |page, window, cx| {
        page.select("Default".into(), window, cx);
        page.select("Gaming".into(), window, cx);
        assert!(page.custom_open);
    });
}

#[gpui_kit::test]
fn own_curves_are_deleted_only_after_asking(cx: &mut TestAppContext) {
    cx.update(|cx| {
        start(None, cx);
        load_sample(cx);
    });
    let mut page = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| Page::new(window, cx));
        page = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    cx.run_until_parked();
    let Some(page) = page else {
        panic!("no page");
    };

    page.update_in(cx, |page, window, cx| {
        page.select("Gaming".into(), window, cx);
        page.ask_to_drop_curves(window, cx);
    });
    cx.run_until_parked();
    assert!(cx.update(|window, cx| window.has_active_dialog(cx)));
    page.update(cx, |page, cx| {
        assert_eq!(kept(page), (Some(SimpleChoice::Custom), Some(160), 2));

        page.drop_curves(cx);
        assert_eq!(kept(page), (Some(SimpleChoice::Custom), Some(160), 0));
    });
}

#[gpui_kit::test]
fn a_locked_profile_asks_and_sends_nothing(cx: &mut TestAppContext) {
    cx.update(|cx| {
        start(None, cx);
        load_sample(cx);
    });
    let mut page = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| Page::new(window, cx));
        page = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    cx.run_until_parked();
    let Some(page) = page else {
        panic!("no page");
    };

    page.update_in(cx, |page, window, cx| page.press_use(window, cx));
    cx.run_until_parked();

    assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
}

#[gpui_kit::test]
fn a_confirmed_profile_turns_control_on_and_is_used(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    cx.update(|_, cx| service::single_copy_held(cx));
    // A named mode can be kept once each power mode has been used.
    let learn = [
        Request::EnableControl,
        Request::ApplyPowerMode { index: 3 },
        Request::ApplyPowerMode { index: 1 },
        Request::DisableControl,
    ];
    for request in learn {
        cx.update(|_, cx| service::send(request, cx));
        cx.run_until_parked();
    }

    page.update(cx, |page, cx| {
        page.pick_choice(SimpleChoice::Quiet, cx);
    });
    cx.run_until_parked();
    page.update(cx, |page, cx| page.confirmed_use("Default".into(), cx));
    cx.run_until_parked();

    let used = cx.update(|_, cx| {
        let service = service::state(cx);
        let last = service.read(cx).last_profile_apply();
        last.map(|last| (last.name.clone(), last.power_mode.clone()))
    });
    assert_eq!(used, Some(("Default".into(), PartResult::Done)));

    let shown =
        |cx: &mut VisualTestContext| page.update(cx, |page, cx| page.shown_result("Default", cx));
    assert_eq!(shown(cx), [("Power mode: done.".to_owned(), true)]);
    cx.update(|_, cx| service::send(Request::DisableControl, cx));
    cx.run_until_parked();
    assert_eq!(shown(cx), []);
    // It stays gone when control comes back.
    cx.update(|_, cx| service::send(Request::EnableControl, cx));
    cx.run_until_parked();
    assert_eq!(shown(cx), []);
}

#[gpui_kit::test]
fn a_profile_keeps_full_gaming(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    page.update(cx, |page, cx| {
        page.pick_choice(SimpleChoice::FullGaming, cx);
    });
    cx.run_until_parked();

    let kept = page.update(cx, |page, _| {
        marked(page.profile().and_then(|profile| profile.fans.as_ref()))
    });
    assert_eq!(kept, Some(SimpleChoice::FullGaming));
}

#[gpui_kit::test]
fn a_menu_is_chosen_from_and_closed_with_the_keyboard(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    let stored = |page: &Entity<Page>, cx: &mut VisualTestContext| {
        page.update(cx, |page, cx| {
            let menu = page.menu.state().read(cx);
            let mode = page.profile().and_then(stored_mode);
            (menu.selected_value().cloned(), mode)
        })
    };
    let open = |page: &Entity<Page>, cx: &mut VisualTestContext| {
        page.update_in(cx, |page, window, cx| {
            window.activate_window();
            let menu = page.menu.state().clone();
            menu.update(cx, |menu, cx| menu.focus(window, cx));
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
    };
    page.update_in(cx, |page, window, cx| {
        page.select("Gaming".into(), window, cx);
    });
    cx.run_until_parked();
    let chosen = (Some("Balanced Performance".into()), Some(161));

    open(&page, cx);
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(stored(&page, cx), chosen);

    open(&page, cx);
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(stored(&page, cx), chosen);
}

#[gpui_kit::test]
fn tab_keeps_the_focused_control_in_view_with_long_lists(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    cx.simulate_resize(size(px(1024.), px(480.)));
    page.update_in(cx, |page, window, cx| {
        window.activate_window();
        page.select("Gaming".into(), window, cx);
        page.change(lengthen_lists, cx);
    });
    cx.run_until_parked();
    // A key press makes the focus changes keyboard ones.
    cx.simulate_keystrokes("a");

    for backwards in [false, true] {
        // More steps than there are controls, so that every one is visited.
        for step in 0..90 {
            page.update(cx, |page, _| page.reveal.focused_block.set(None));
            cx.update(|window, cx| {
                if backwards {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
            });
            cx.run_until_parked();
            // Draw again, at the position the page scrolled to.
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();

            let (block, view) = page.update(cx, |page, _| {
                let reveal = &page.reveal;
                (reveal.focused_block.get(), reveal.scroll.bounds())
            });
            let Some(block) = block else {
                panic!("step {step}, backwards {backwards}: focus is in no block");
            };
            assert!(
                block.top() >= view.top() - px(1.) && block.bottom() <= view.bottom() + px(1.),
                "step {step}, backwards {backwards}: {block:?} is outside {view:?}"
            );
        }
    }
}

/// 30 lights: a list far taller than the window.
fn lengthen_lists(profile: &mut Profile) {
    let Some(first) = profile.lights.settings().first().cloned() else {
        return;
    };
    let settings = (0..30).map(|light| {
        let mut setting = first.clone();
        setting.light.light = light;
        setting
    });
    if let Ok(lights) = ProfileLights::from_saved(settings.collect()) {
        profile.lights = lights;
    }
}

#[gpui_kit::test]
fn every_control_reached_by_keyboard_explains_itself(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    page.update_in(cx, |page, window, cx| {
        window.activate_window();
        page.select("Gaming".into(), window, cx);
    });
    cx.run_until_parked();
    // A key press makes the focus changes keyboard ones.
    cx.simulate_keystrokes("a");

    // More steps than there are controls, so that every one is visited.
    for step in 0..30 {
        cx.update(|window, cx| window.focus_next(cx));
        cx.run_until_parked();
        // Draw again, at the position the page scrolled to.
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();

        assert!(
            cx.debug_bounds("explanation").is_some(),
            "step {step} has no explanation"
        );
    }
}

#[gpui_kit::test]
fn the_choices_stand_above_use_this_profile(cx: &mut TestAppContext) {
    let (_, cx) = page(cx);

    let cards = cx.debug_bounds("choice-cards");
    let button = cx.debug_bounds("profile-use");

    let (Some(cards), Some(button)) = (cards, button) else {
        panic!("cards {cards:?}, button {button:?}");
    };
    assert!(cards.bottom() <= button.top());
}

/// The page in a 1280 by 720 window, under the title and tabs and over the
/// status bar.
const PAGE_AT_720P: (f32, f32) = (1280., 608.);

#[gpui_kit::test]
fn use_this_profile_is_in_view_at_720p_for_a_profile_with_a_choice(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    cx.simulate_resize(size(px(PAGE_AT_720P.0), px(PAGE_AT_720P.1)));
    // Picking also brings the save bar, which takes room below the page.
    page.update(cx, |page, cx| page.pick_choice(SimpleChoice::Quiet, cx));
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();

    let view = page.update(cx, |page, _| page.reveal.scroll.bounds());
    let button = cx.debug_bounds("profile-use");

    assert!(
        button.is_some_and(|button| button.bottom() <= view.bottom()),
        "{button:?} is below {view:?}"
    );
}

/// Below this a card cuts off the check mark beside "Maximum fans".
const NAME_FITS: f32 = 200.;

/// The five cards of a page of this size, one of them with a reason.
fn cards_at(size_of_page: (f32, f32), cx: &mut TestAppContext) -> Vec<Bounds<Pixels>> {
    let (page, cx) = page(cx);
    cx.simulate_resize(size(px(size_of_page.0), px(size_of_page.1)));
    page.update(cx, |page, cx| {
        page.hardware.g_mode = Some("This computer does not report G-Mode.");
        cx.notify();
    });
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let cards: Vec<_> = [
        "choice-card-0",
        "choice-card-1",
        "choice-card-2",
        "choice-card-3",
        "choice-card-4",
    ]
    .into_iter()
    .filter_map(|card| cx.debug_bounds(card))
    .collect();
    assert_eq!(cards.len(), 5);
    assert!(
        cards.iter().all(|card| card.size.width >= px(NAME_FITS)),
        "{cards:?}"
    );
    cards
}

fn level(cards: &[Bounds<Pixels>]) -> bool {
    cards
        .windows(2)
        .all(|pair| pair[0].top() == pair[1].top() && pair[0].size.height == pair[1].size.height)
}

#[gpui_kit::test]
fn a_narrow_window_has_rows_of_three_and_two_cards(cx: &mut TestAppContext) {
    // The smallest window, under its title and tabs and over its status bar.
    let cards = cards_at((1024., 528.), cx);

    assert!(level(&cards[..3]) && level(&cards[3..]), "{cards:?}");
    assert!(cards[3].top() > cards[0].bottom(), "{cards:?}");
}

#[gpui_kit::test]
fn a_wide_window_has_the_five_cards_in_one_row(cx: &mut TestAppContext) {
    let cards = cards_at((1920., 968.), cx);

    assert!(level(&cards), "{cards:?}");
}

#[gpui_kit::test]
fn a_profile_waiting_for_power_modes_offers_to_set_them_up(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    cx.update(|_, cx| service::single_copy_held(cx));
    cx.run_until_parked();
    assert!(cx.debug_bounds("profile-set-up").is_none());

    // Nothing has been applied yet, so no mode is known.
    page.update(cx, |page, cx| page.pick_choice(SimpleChoice::Quiet, cx));
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();

    assert!(cx.debug_bounds("profile-set-up").is_some());
}

/// A second copy can never turn control on, so there is nothing to set up.
#[gpui_kit::test]
fn a_second_copy_is_not_asked_to_set_up_modes(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    page.update(cx, |page, cx| page.pick_choice(SimpleChoice::Quiet, cx));
    cx.run_until_parked();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();

    let why = cx.update(|_, cx| service::state(cx).read(cx).cannot_turn_on());
    assert!(why.is_some());
    assert!(cx.debug_bounds("profile-set-up").is_none());
}
