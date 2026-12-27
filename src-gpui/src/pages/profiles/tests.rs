use std::num::NonZeroU8;
use std::sync::Arc;

use alien_backend::{MockBackend, MockScenario};
use alien_core::{Applications, Profile, ProfileLights};
use gpui_kit::component::WindowExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{Entity, TestAppContext, VisualTestContext, px, size};

use super::actions::Group;
use super::hardware::probe;
use super::menus::Menu;
use super::{Page, Source};

fn page(cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init(cx);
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
fn a_path_that_is_not_local_is_refused(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);

    page.update_in(cx, |page, window, cx| {
        page.application.update(cx, |input, cx| {
            input.set_value("\\\\server\\game.exe", window, cx);
        });
        page.add_application(window, cx);

        assert!(page.path_error.is_some());
        let paths = page
            .profile()
            .map(|p| p.triggers.applications.paths().len());
        assert_eq!(paths, Some(0));
    });
}

#[gpui_kit::test]
fn a_read_error_shows_no_profiles(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);

    page.update_in(cx, |page, window, cx| {
        page.set_config(Err("The file is damaged.".into()), window, cx);
        assert!(matches!(page.source, Source::Failed(_)));
        assert!(page.profile().is_none());
    });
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
    assert!(gaming.priority && gaming.triggers.ac_power);
    Group::Automatic.reset(&mut gaming);
    assert!(!gaming.priority && !gaming.triggers.ac_power);
    assert!(!gaming.software_effects);
}

#[gpui_kit::test]
fn menus_follow_the_profile_and_keep_an_unlisted_value(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    let shown = |menu, page: &Page, cx: &gpui_kit::App| {
        page.menus.state(menu).read(cx).selected_value().cloned()
    };

    page.update_in(cx, |page, window, cx| {
        page.select("Gaming".into(), window, cx);
    });
    cx.run_until_parked();
    page.update(cx, |page, cx| {
        assert_eq!(shown(Menu::Battery, page, cx), Some("Quiet".into()));
        // A key saved by hand that the menu does not offer.
        page.change(|profile| profile.triggers.key = NonZeroU8::new(65), cx);
    });
    cx.run_until_parked();
    page.update(cx, |page, cx| {
        assert_eq!(shown(Menu::Key, page, cx), Some("Key code 65".into()));
        page.pick(Menu::PluggedIn, None, cx);
    });
    cx.run_until_parked();
    page.update(cx, |page, cx| {
        assert_eq!(
            shown(Menu::Battery, page, cx),
            Some("Same as plugged in".into())
        );
    });
}

#[gpui_kit::test]
fn a_menu_is_chosen_from_and_closed_with_the_keyboard(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    let shown = |page: &Entity<Page>, cx: &mut VisualTestContext| {
        page.update(cx, |page, cx| {
            let state = page.menus.state(Menu::Refresh).read(cx);
            let rate = page.profile().and_then(|profile| profile.refresh_rate);
            (
                state.selected_value().cloned(),
                rate.map(|rate| rate.hertz()),
            )
        })
    };
    let open = |page: &Entity<Page>, cx: &mut VisualTestContext| {
        page.update_in(cx, |page, window, cx| {
            window.activate_window();
            let menu = page.menus.state(Menu::Refresh).clone();
            menu.update(cx, |menu, cx| menu.focus(window, cx));
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
    };

    open(&page, cx);
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(shown(&page, cx), (Some("60 Hz".into()), Some(60)));

    open(&page, cx);
    cx.simulate_keystrokes("down");
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(shown(&page, cx), (Some("60 Hz".into()), Some(60)));
}

#[gpui_kit::test]
fn own_settings_with_something_to_lose_are_not_deleted_without_asking(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init(cx);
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
        page.automatic_open = true;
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

/// 30 programs and 30 lights: lists far taller than the window.
fn lengthen_lists(profile: &mut Profile) {
    let paths: Vec<String> = (0..30)
        .map(|number| format!("C:\\Games\\{number}.exe"))
        .collect();
    if let Ok(applications) = Applications::try_from(paths) {
        profile.triggers.applications = applications;
    }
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
