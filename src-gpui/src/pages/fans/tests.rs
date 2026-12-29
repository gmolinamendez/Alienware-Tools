use std::rc::Rc;
use std::sync::Arc;

use alien_backend::{BackendError, MockBackend, MockScenario};
use alien_core::{Celsius, CurvePoint};
use gpui_kit::{
    Entity, KeyUpEvent, Keystroke, Modifiers, MouseButton, TestAppContext, VisualTestContext,
    point, px, size,
};

use super::draft::Command;
use super::{Data, Page};

fn page(scenario: MockScenario, cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init_with(Arc::new(MockBackend::new(scenario)), cx);
        crate::service::init(None, cx);
    });
    let (page, cx) = cx.add_window_view(Page::new);
    // What the tests drive is under "Custom".
    page.update(cx, |page, cx| page.open_custom(cx));
    cx.run_until_parked();
    (page, cx)
}

#[gpui_kit::test]
fn a_working_backend_gives_data(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);
    page.update(cx, |page, _| {
        assert!(page.failure.is_none());
        assert_eq!(
            page.data.as_ref().map(|data| data.snapshot.fans.len()),
            Some(2)
        );
    });
}

#[gpui_kit::test]
fn a_closed_sensor_list_keeps_the_sensors_that_drive_the_fan(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::FourFans, cx);
    page.update_in(cx, |page, window, cx| {
        assert!(!page.sensors_open);
        page.draft.set_active(10, true);
        page.after_edit(Ok(()), window, cx);
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("sensor-row-10").is_some());
    assert!(cx.debug_bounds("sensor-row-0").is_none());

    page.update(cx, |page, cx| {
        page.sensors_open = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("sensor-row-0").is_some());
}

#[gpui_kit::test]
fn a_nonsense_sensor_stays_listed_and_is_no_point_on_the_plot(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::FourFans, cx);
    page.update_in(cx, |page, window, cx| {
        page.draft.set_active(1, true);
        page.after_edit(Ok(()), window, cx);
        let Some(data) = page.data.clone() else {
            panic!("no reading");
        };
        assert_eq!(page.scene(cx).markers.len(), 1);
        let mut snapshot = data.snapshot.clone();
        // One that drives this fan and one that does not.
        for sensor in [1, 2] {
            snapshot.temperatures[sensor].temperature = Celsius::new(130.).ok();
        }
        let capabilities = data.capabilities;
        page.data = Some(Rc::new(Data {
            capabilities,
            snapshot,
        }));
        assert!(page.scene(cx).markers.is_empty());
        // What the curves ask for still takes the raw value.
        let asked = page.draft.demanded_boost(|sensor| page.temperature(sensor));
        assert_eq!(asked, Some(100));
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("sensor-row-2").is_some());
    // The long line wraps inside its row.
    let row = cx.debug_bounds("sensor-row-1").map(|row| row.right());
    let line = cx.debug_bounds("sensor-reading-1").map(|line| line.right());
    assert!(
        row.is_some() && line.is_some() && line <= row,
        "{line:?} {row:?}"
    );
}

#[gpui_kit::test]
fn the_warning_of_a_ticked_unread_sensor_wraps_inside_its_row(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::FourFans, cx);
    // The last sensor of this computer is never read.
    page.update_in(cx, |page, window, cx| {
        page.draft.set_active(10, true);
        page.after_edit(Ok(()), window, cx);
    });
    cx.run_until_parked();

    let row = cx.debug_bounds("sensor-row-10").map(|row| row.right());
    let line = cx
        .debug_bounds("sensor-reading-10")
        .map(|line| line.right());
    assert!(
        row.is_some() && line.is_some() && line <= row,
        "{line:?} {row:?}"
    );
}

#[gpui_kit::test]
fn a_long_hottest_name_does_not_move_the_sensor_rows(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::FourFans, cx);
    cx.simulate_resize(size(px(1024.), px(900.)));
    let top_with_hottest_named = |name: &str, cx: &mut VisualTestContext| {
        page.update(cx, |page, cx| {
            let Some(data) = page.data.clone() else {
                panic!("no reading");
            };
            let mut snapshot = data.snapshot.clone();
            snapshot.temperatures[2].name = name.to_owned();
            let capabilities = data.capabilities;
            page.data = Some(Rc::new(Data {
                capabilities,
                snapshot,
            }));
            page.sensors_open = true;
            cx.notify();
        });
        cx.run_until_parked();
        cx.debug_bounds("sensor-row-0").map(|row| row.top())
    };

    let short = top_with_hottest_named("SSD", cx);
    let long = top_with_hottest_named("Samsung SSD 990 PRO with Heatsink 4TB sensor 2", cx);

    assert!(short.is_some());
    assert_eq!(long, short);
}

#[gpui_kit::test]
fn no_fan_device_leaves_no_data(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::NoFanDevice, cx);
    page.update(cx, |page, _| {
        assert!(matches!(
            page.failure.as_deref(),
            Some(BackendError::NoFanDevice)
        ));
        assert!(page.data.is_none());
    });
}

#[gpui_kit::test]
fn missing_rights_are_reported(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::NotAdministrator, cx);
    page.update(cx, |page, _| {
        assert!(matches!(
            page.failure.as_deref(),
            Some(BackendError::NotAdministrator)
        ));
    });
}

#[gpui_kit::test]
fn the_curve_can_be_edited_from_the_keyboard(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);
    page.update_in(cx, |page, window, cx| {
        page.draft.set_active(0, true);
        page.after_edit(Ok(()), window, cx);
        page.plot_focus.focus(window, cx);
    });
    cx.run_until_parked();

    cx.simulate_keystrokes("insert shift-up");

    page.update(cx, |page, _| {
        let boost = page
            .draft
            .curve()
            .and_then(|curve| curve.points().get(1))
            .map(|point| point.boost);
        assert_eq!(boost, Some(55));
        assert_eq!(page.columns.len(), 3);
    });
}

/// A page with one curve of three points, drawn and ready for input.
fn with_curve(cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
    let (page, cx) = page(MockScenario::Normal, cx);
    page.update_in(cx, |page, window, cx| {
        page.draft.set_active(0, true);
        let result = page.draft.run(Command::Insert);
        page.after_edit(result, window, cx);
    });
    cx.run_until_parked();
    (page, cx)
}

fn middle(page: &Page) -> Option<CurvePoint> {
    page.draft.curve()?.points().get(1).copied()
}

#[gpui_kit::test]
fn a_typed_table_value_changes_the_curve(cx: &mut TestAppContext) {
    let (page, cx) = with_curve(cx);
    let type_temperature = |text: &'static str, cx: &mut VisualTestContext| {
        page.update_in(cx, |page, window, cx| {
            let input = page.columns.get(1).map(|column| column.temperature.clone());
            if let Some(input) = input {
                input.update(cx, |input, cx| {
                    input.focus(window, cx);
                    input.set_value(text, window, cx);
                });
            }
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
    };

    type_temperature("70", cx);
    page.update(cx, |page, _| {
        assert_eq!(middle(page), Some(CurvePoint::new(70, 50)));
    });

    type_temperature("hot", cx);
    page.update(cx, |page, cx| {
        assert_eq!(middle(page), Some(CurvePoint::new(70, 50)));
        assert!(page.notice.is_some());
        let text = page
            .columns
            .get(1)
            .map(|column| column.temperature.read(cx).value());
        assert_eq!(text.as_deref(), Some("70"));
    });
}

#[gpui_kit::test]
fn a_drag_is_one_undo_step(cx: &mut TestAppContext) {
    let (page, cx) = with_curve(cx);
    let bounds = page.update(cx, |page, _| page.plot_bounds.get());
    let at = |across: f32, down: f32| {
        point(
            bounds.origin.x + bounds.size.width * across,
            bounds.origin.y + bounds.size.height * down,
        )
    };
    let held = Some(MouseButton::Left);

    cx.simulate_mouse_down(at(0.5, 0.5), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(at(0.6, 0.4), held, Modifiers::default());
    cx.simulate_mouse_move(at(0.7, 0.2), held, Modifiers::default());
    cx.simulate_mouse_up(at(0.7, 0.2), MouseButton::Left, Modifiers::default());

    page.update(cx, |page, _| {
        assert_eq!(middle(page), Some(CurvePoint::new(70, 80)));
        assert_eq!(page.draft.run(Command::Undo), Ok(()));
        assert_eq!(middle(page), Some(CurvePoint::new(50, 50)));
    });
}

#[gpui_kit::test]
fn delete_during_a_drag_moves_no_other_point(cx: &mut TestAppContext) {
    let (page, cx) = with_curve(cx);
    let bounds = page.update(cx, |page, _| page.plot_bounds.get());
    let at = |across: f32, down: f32| {
        point(
            bounds.origin.x + bounds.size.width * across,
            bounds.origin.y + bounds.size.height * down,
        )
    };

    cx.simulate_mouse_down(at(0.5, 0.5), MouseButton::Left, Modifiers::default());
    cx.simulate_keystrokes("delete");
    cx.simulate_mouse_move(at(0.7, 0.2), Some(MouseButton::Left), Modifiers::default());
    cx.simulate_mouse_up(at(0.7, 0.2), MouseButton::Left, Modifiers::default());

    page.update(cx, |page, _| {
        let points = page.draft.curve().map(|curve| curve.points().to_vec());
        let ends = vec![CurvePoint::new(0, 0), CurvePoint::new(100, 100)];
        assert_eq!(points, Some(ends));
    });
}

#[gpui_kit::test]
fn a_typed_number_survives_a_click_on_the_plot(cx: &mut TestAppContext) {
    let (page, cx) = with_curve(cx);
    page.update_in(cx, |page, window, cx| {
        if let Some(column) = page.columns.get(1) {
            column.boost.clone().update(cx, |input, cx| {
                input.focus(window, cx);
                input.set_value("300", window, cx);
            });
        }
    });
    cx.run_until_parked();
    let bounds = page.update(cx, |page, _| page.plot_bounds.get());
    let empty = point(
        bounds.origin.x + bounds.size.width * 0.8,
        bounds.origin.y + bounds.size.height * 0.9,
    );

    cx.simulate_mouse_down(empty, MouseButton::Left, Modifiers::default());

    page.update(cx, |page, _| {
        assert_eq!(middle(page), Some(CurvePoint::new(50, 100)));
    });
}

#[gpui_kit::test]
fn focus_below_the_fold_scrolls_the_page(cx: &mut TestAppContext) {
    let (page, cx) = with_curve(cx);
    cx.simulate_resize(size(px(1024.), px(420.)));
    cx.run_until_parked();

    // A key press makes the next focus change a keyboard one.
    cx.simulate_keystrokes("a");
    focus_middle_boost(&page, cx, None);

    page.update(cx, |page, _| {
        assert!(page.reveal.scroll.offset().y < px(0.));
    });
}

#[gpui_kit::test]
fn a_drag_starts_from_a_focused_table_cell(cx: &mut TestAppContext) {
    let (page, cx) = with_curve(cx);
    focus_middle_boost(&page, cx, None);
    let bounds = page.update(cx, |page, _| page.plot_bounds.get());
    let at = |across: f32, down: f32| {
        point(
            bounds.origin.x + bounds.size.width * across,
            bounds.origin.y + bounds.size.height * down,
        )
    };

    cx.simulate_mouse_down(at(0.5, 0.5), MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_move(at(0.7, 0.2), Some(MouseButton::Left), Modifiers::default());
    cx.simulate_mouse_up(at(0.7, 0.2), MouseButton::Left, Modifiers::default());

    page.update(cx, |page, _| {
        assert_eq!(middle(page), Some(CurvePoint::new(70, 80)));
    });
}

#[gpui_kit::test]
fn a_typed_number_stays_on_its_point_when_one_is_inserted_before(cx: &mut TestAppContext) {
    let (page, cx) = with_curve(cx);
    focus_middle_boost(&page, cx, Some("80"));
    let bounds = page.update(cx, |page, _| page.plot_bounds.get());
    let early = point(
        bounds.origin.x + bounds.size.width * 0.2,
        bounds.origin.y + bounds.size.height * 0.9,
    );

    cx.simulate_mouse_down(early, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_mouse_up(early, MouseButton::Left, Modifiers::default());

    page.update(cx, |page, _| {
        let points = page.draft.curve().map(|curve| curve.points().to_vec());
        let expected = [(0, 0), (20, 10), (50, 80), (100, 100)];
        let expected = expected.map(|(at, boost)| CurvePoint::new(at, boost));
        assert_eq!(points, Some(expected.to_vec()));
    });
}

fn focus_middle_boost(
    page: &Entity<Page>,
    cx: &mut VisualTestContext,
    typed: Option<&'static str>,
) {
    // Focus and blur are only reported in an active window.
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    page.update_in(cx, |page, window, cx| {
        if let Some(column) = page.columns.get(1) {
            column.boost.clone().update(cx, |input, cx| {
                input.focus(window, cx);
                if let Some(typed) = typed {
                    input.set_value(typed, window, cx);
                }
            });
        }
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_press_on_a_half_hidden_plot_does_not_scroll(cx: &mut TestAppContext) {
    let (page, cx) = with_curve(cx);
    cx.simulate_resize(size(px(1024.), px(420.)));
    cx.run_until_parked();
    let bounds = page.update(cx, |page, _| page.plot_bounds.get());
    let top = point(
        bounds.origin.x + bounds.size.width * 0.8,
        bounds.origin.y + px(4.),
    );

    cx.simulate_mouse_down(top, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();

    page.update(cx, |page, _| {
        assert_eq!(page.reveal.scroll.offset().y, px(0.));
    });
}

#[gpui_kit::test]
fn the_empty_curve_opens_the_sensor_list(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);
    // The page in a 1280 by 720 window, under the title and tabs and over the
    // status bar.
    cx.simulate_resize(size(px(1280.), px(608.)));
    cx.run_until_parked();
    let button = cx
        .debug_bounds("choose-sensor")
        .map(|bounds| bounds.center());
    let Some(button) = button else {
        panic!("no button beside the empty curve");
    };

    cx.simulate_click(button, Modifiers::default());
    cx.run_until_parked();

    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(cx.debug_bounds("choose-sensor").is_none());
    let view = page.update(cx, |page, _| page.reveal.scroll.bounds());
    let row = cx.debug_bounds("sensor-row-0");
    let Some(row) = row else {
        panic!("the list did not open");
    };
    assert!(
        row.top() >= view.top() && row.bottom() <= view.bottom(),
        "{row:?} is outside {view:?}"
    );

    // The focus is on the list's header: Enter closes the list again.
    cx.simulate_keystrokes("enter");
    if let Ok(keystroke) = Keystroke::parse("enter") {
        cx.simulate_event(KeyUpEvent { keystroke });
    }
    cx.run_until_parked();
    page.update(cx, |page, _| assert!(!page.sensors_open));
}

#[gpui_kit::test]
fn the_processor_menus_show_only_when_its_card_is_opened(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);
    assert!(cx.debug_bounds("processor-header").is_some());
    assert!(cx.debug_bounds("boost-menus").is_none());

    page.update(cx, |page, cx| {
        page.processor_open = true;
        cx.notify();
    });
    cx.run_until_parked();

    assert!(cx.debug_bounds("boost-menus").is_some());
}
