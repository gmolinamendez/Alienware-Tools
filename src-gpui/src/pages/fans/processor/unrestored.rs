//! A boost mode set before the app closed unexpectedly, and the one button that
//! puts the old one back.

use std::rc::Rc;

use alien_core::BoostReturn;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, SharedString, Window, div};

use super::{SUPPLIES, WRITING, boost_name};
use crate::components::locked::locked_control;
use crate::pages::fans::Page;
use crate::pages::fans::apply::{Change, apply_button, cooling};
use crate::service::{self, Request};
use crate::theme::size::*;

const STILL_SET: &str = "The CPU boost mode is still the one this app set before it closed \
                         unexpectedly.";
const PUT_BACK: &str = "Put the old mode back";
const RETURNS: &str = "The CPU boost mode from before the app changed it returns.";

pub(super) fn line(window: &mut Window, cx: &mut Context<Page>) -> Option<AnyElement> {
    let control = service::state(cx);
    let control = control.read(cx).control();
    let (unrestored, writing) = (control.boost_unrestored()?, control.boost_writing());
    let button = if writing && cooling(cx).on {
        locked_control("restore-boost", PUT_BACK, WRITING, window, cx).into_any_element()
    } else {
        let change = Change {
            action: PUT_BACK,
            lines: what_returns(unrestored),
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

/// The question names each mode that comes back.
fn what_returns(back: BoostReturn) -> Vec<SharedString> {
    let modes = [back.plugged_in, back.on_battery];
    let named = SUPPLIES.iter().zip(modes).filter_map(|(supply, code)| {
        code.map(|code| SharedString::from(format!("{supply}: {}", boost_name(code))))
    });
    std::iter::once(SharedString::from(RETURNS))
        .chain(named)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_names_only_the_modes_that_come_back() {
        let lines = what_returns(BoostReturn {
            plugged_in: Some(1),
            on_battery: None,
        });

        assert_eq!(lines, [RETURNS, "Plugged in: Enabled"]);
    }
}
