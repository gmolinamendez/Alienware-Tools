use gpui_kit::TestAppContext;

use super::*;
use crate::service::state;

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
