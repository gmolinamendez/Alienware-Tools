use std::sync::Arc;

use alien_backend::{MockBackend, MockScenario};
use alien_core::{Profile, ProfileLights};
use alien_store::Store;
use gpui_kit::component::WindowExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{Entity, TestAppContext, VisualTestContext, px, size};

use super::actions::Group;
use super::hardware::probe;
use super::menus::Menu;
use super::{Page, Source};
use crate::service::{self, Request};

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
    let request = Request::ChangeProfiles {
        profiles: Box::new(config.profiles),
        shared_fans: Box::new(config.shared_fans),
    };
    service::send(request, cx);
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

    page.update(cx, |page, cx| page.save(cx));
    cx.run_until_parked();
    assert!(!unsaved(cx));
    let written = Store::new(folder.clone()).load().ok().flatten();
    assert_eq!(written.map(|config| config.profiles.list().len()), Some(2));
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

#[test]
fn missing_hardware_only_disables_its_own_options() {
    let no_fans = probe(&MockBackend::new(MockScenario::NoFanDevice));
    assert!(no_fans.fans.is_some() && no_fans.lights.is_none());
    let no_lights = probe(Arc::new(MockBackend::new(MockScenario::NoLightDevice)).as_ref());
    assert!(no_lights.fans.is_none() && no_lights.lights.is_some());
}

#[test]
fn resetting_a_group_leaves_the_others() {
    let config = super::sample::config();
    let Some(mut gaming) = config.profiles.list().get(1).cloned() else {
        panic!("the sample lost its second profile");
    };
    Group::Power.reset(&mut gaming);
    assert!(gaming.fans.is_none());
    assert!(!gaming.lights.settings().is_empty());
    Group::Lights.reset(&mut gaming);
    assert!(gaming.lights.settings().is_empty());
    // What the page does not show is kept.
    assert!(gaming.priority && gaming.triggers.ac_power && !gaming.software_effects);
}

#[gpui_kit::test]
fn menus_follow_the_profile(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    let shown = |page: &Page, cx: &gpui_kit::App| {
        let menu = page.menus.state(Menu::Battery).read(cx);
        menu.selected_value().cloned()
    };

    page.update_in(cx, |page, window, cx| {
        page.select("Gaming".into(), window, cx);
    });
    cx.run_until_parked();
    page.update(cx, |page, cx| {
        assert_eq!(shown(page, cx), Some("Quiet".into()));
        page.pick(Menu::PluggedIn, None, cx);
    });
    cx.run_until_parked();
    page.update(cx, |page, cx| {
        assert_eq!(shown(page, cx), Some("Same as plugged in".into()));
    });
}

#[gpui_kit::test]
fn a_menu_is_chosen_from_and_closed_with_the_keyboard(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    let stored = |page: &Entity<Page>, cx: &mut VisualTestContext| {
        page.update(cx, |page, cx| {
            let menu = page.menus.state(Menu::PluggedIn).read(cx);
            let mode = page.profile().and_then(|p| Menu::PluggedIn.stored(p));
            (menu.selected_value().cloned(), mode)
        })
    };
    let open = |page: &Entity<Page>, cx: &mut VisualTestContext| {
        page.update_in(cx, |page, window, cx| {
            window.activate_window();
            let menu = page.menus.state(Menu::PluggedIn).clone();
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
fn own_settings_with_something_to_lose_are_not_deleted_without_asking(cx: &mut TestAppContext) {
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
        page.set_own_fans(false, window, cx);
    });
    cx.run_until_parked();

    assert!(cx.update(|window, cx| window.has_active_dialog(cx)));
    page.update(cx, |page, _| {
        assert!(page.profile().is_some_and(|profile| profile.fans.is_some()));
    });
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

    // The Save button is above the scrolling part, so it is in no block.
    let mut in_no_block = 0;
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
                in_no_block += 1;
                continue;
            };
            assert!(
                block.top() >= view.top() - px(1.) && block.bottom() <= view.bottom() + px(1.),
                "step {step}, backwards {backwards}: {block:?} is outside {view:?}"
            );
        }
    }
    // One stop in ten or more controls, over 180 steps.
    assert!(in_no_block <= 18, "{in_no_block} stops were in no block");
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
