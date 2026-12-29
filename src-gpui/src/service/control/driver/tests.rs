use std::sync::Arc;

use alien_backend::{CoolingControl, MockBackend};
use gpui_kit::TestAppContext;

use super::*;
use crate::service::control::session::Report;
use crate::service::state;
use crate::service::{LastWrite, Setting, WriteOutcome};

/// The loop may still report a step of the curves it had before.
#[gpui_kit::test]
fn a_step_of_the_old_curves_does_not_confirm_the_new(cx: &mut TestAppContext) {
    cx.update(|cx| {
        crate::backend::init(cx);
        crate::service::init(None, cx);
    });
    let reading = alien_backend::MockBackend::default();
    let reading = alien_backend::ReadBackend::thermal_snapshot(&reading).ok();
    let tick = |plan| LoopEvent::Tick {
        reading: reading.clone(),
        wrote: Some(true),
        plan,
    };

    let (old, new) = cx.update(|cx| {
        state(cx).update(cx, |service, cx| {
            service.driver.curves_pending = Some(1);
            service.take_event(tick(0), cx);
            let old = service.control.last_write.is_some();
            service.take_event(tick(1), cx);
            (old, service.control.last_write.is_some())
        })
    });

    assert_eq!((old, new), (false, true));
}

/// Before the loop is reaped, nothing may be asked of the ended session.
#[gpui_kit::test]
fn a_loop_that_ends_turns_control_off_at_once(cx: &mut TestAppContext) {
    cx.update(|cx| {
        crate::backend::init(cx);
        crate::service::init(None, cx);
    });
    let ended = LoopEvent::Ended(LoopReport {
        exit: LoopExit::ModeChanged,
        restore: Restore::Disabled(Ok(Default::default())),
    });

    let enabled = cx.update(|cx| {
        state(cx).update(cx, |service, cx| {
            service.control.enabled = true;
            service.take_event(ended, cx);
            service.control.enabled
        })
    });

    assert!(!enabled);
}

/// Started while curves held manual mode, delivered after they were left.
#[gpui_kit::test]
fn a_reading_from_before_a_mode_write_is_not_warned_about(cx: &mut TestAppContext) {
    let backend = Arc::new(MockBackend::default());
    let shared = backend.clone();
    cx.update(|cx| {
        crate::backend::init_with_writer(shared, cx);
        crate::service::init(None, cx);
    });
    cx.run_until_parked();
    let other = CoolingControl::new(backend);
    let set_manual = other.enable(false).map(|(permit, _)| {
        let normal = other.set_power_mode(&permit, 1);
        (normal, other.set_power_mode(&permit, 0))
    });
    assert!(matches!(set_manual, Ok((Ok(_), Ok(_)))));

    cx.update(|cx| {
        state(cx).update(cx, |service, cx| {
            service.control.enabled = true;
            service.read(cx);
            service.control.expect_mode(&Report {
                write: Some(LastWrite {
                    setting: Setting::PowerMode,
                    outcome: WriteOutcome::Confirmed,
                }),
                normal_mode: Some(0xa0),
                ..Default::default()
            });
        })
    });
    cx.run_until_parked();

    let warned = cx.update(|cx| state(cx).read(cx).control().manual_not_ours);
    assert!(!warned);
}

#[gpui_kit::test]
fn a_guarded_write_leaves_a_mode_on_its_way_pending(cx: &mut TestAppContext) {
    cx.update(|cx| {
        crate::backend::init(cx);
        crate::service::init(None, cx);
    });
    let wrote = |setting| Report {
        write: Some(LastWrite {
            setting,
            outcome: WriteOutcome::Confirmed,
        }),
        curves_running: true,
        ..Report::default()
    };

    let pending = cx.update(|cx| {
        state(cx).update(cx, |service, cx| {
            service.driver.mode_pending = true;
            service.take_in(wrote(Setting::Tcc), cx);
            let after_limit = service.driver.mode_pending;
            service.take_in(wrote(Setting::PowerMode), cx);
            (after_limit, service.driver.mode_pending)
        })
    });

    assert_eq!(pending, (true, false));
}
