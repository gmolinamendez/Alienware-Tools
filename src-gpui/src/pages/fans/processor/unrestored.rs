//! A boost mode set before the app closed unexpectedly, and the one button that
//! puts the old one back.

use std::rc::Rc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, SharedString, Window, div};

use super::WRITING;
use crate::components::locked::locked_control;
use crate::pages::fans::Page;
use crate::pages::fans::apply::{Change, apply_button, cooling};
use crate::service::{self, Request};
use crate::theme::size::*;

const STILL_SET: &str = "The CPU boost mode is still the one this app set before it closed \
                         unexpectedly.";
const PUT_BACK: &str = "Put the old mode back";
const WHAT_RETURNS: &str = "The CPU boost mode from before the app changed it returns.";

pub(super) fn line(window: &mut Window, cx: &mut Context<Page>) -> Option<AnyElement> {
    let control = service::state(cx);
    let control = control.read(cx).control();
    let (unrestored, writing) = (control.boost_unrestored(), control.boost_writing());
    if !unrestored {
        return None;
    }
    let button = if writing && cooling(cx).on {
        locked_control("restore-boost", PUT_BACK, WRITING, window, cx).into_any_element()
    } else {
        let change = Change {
            action: PUT_BACK,
            lines: vec![SharedString::from(WHAT_RETURNS)],
            request: Rc::new(|| Request::RestoreCpuBoost),
        };
        apply_button("restore-boost", PUT_BACK, Some(change), window, cx).into_any_element()
    };
    let warning = cx.theme().warning;
    Some(
        div()
            .debug_selector(|| "boost-unrestored".into())
            .flex()
            .flex_col()
            .items_start()
            .gap(SPACE_2)
            .child(div().text_color(warning).child(STILL_SET))
            .child(button)
            .into_any_element(),
    )
}
