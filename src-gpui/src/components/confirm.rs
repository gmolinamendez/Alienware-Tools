//! Confirmation before a hardware write or a destructive action.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, WindowExt as _};
use gpui_kit::prelude::*;
use gpui_kit::{App, FontWeight, SharedString, Window, div};

use crate::components::button::secondary_button;
use crate::theme::size::*;

#[derive(Clone)]
pub struct Confirmation {
    pub title: SharedString,
    /// One line per change, for example "TCC: 100 °C → 95 °C".
    pub changes: Vec<SharedString>,
    /// Names the action ("Apply fan curve"), never "OK".
    pub action: SharedString,
    pub destructive: bool,
}

/// Opens the dialog with focus on Cancel. Only activating the action button
/// runs `on_confirm`; Escape, Cancel and Enter on the dialog itself do not.
pub fn confirm(
    confirmation: Confirmation,
    on_confirm: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let on_confirm = Rc::new(on_confirm);
    let cancel_focus = cx.focus_handle().tab_stop(true);
    let focus = cancel_focus.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let Confirmation {
            title,
            changes,
            action,
            destructive,
        } = confirmation.clone();
        let on_confirm = on_confirm.clone();
        let cancel = secondary_button("confirm-cancel", "Cancel", cx)
            .track_focus(&cancel_focus)
            .on_click(|_, window, cx| window.close_dialog(cx));
        let apply = Button::new("confirm-action")
            .label(action)
            .large()
            .h(CONTROL_HEIGHT)
            .map(|button| {
                if destructive {
                    button.danger()
                } else {
                    button.primary()
                }
            })
            .on_click(move |_, window, cx| {
                window.close_dialog(cx);
                on_confirm(window, cx);
            });
        dialog
            .w(DIALOG_WIDTH)
            .bg(cx.theme().popover)
            // A styled title is the only way to the design's 18 px, and the
            // library then no longer takes the dialog's accessible name from
            // it.
            .title(
                div()
                    .text_size(TYPE_TITLE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            // Enter reaching the dialog must not confirm anything.
            .on_ok(|_, _, _| false)
            .child(div().flex().flex_col().gap(SPACE_1).children(changes))
            .footer(DialogFooter::new().child(cancel).child(apply))
    });
    window.defer(cx, move |window, cx| focus.focus(window, cx));
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use gpui_kit::{Context, Empty, KeyUpEvent, Keystroke, TestAppContext};

    struct Host;

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            Empty
        }
    }

    /// Opens a confirmation, sends `keys` and says whether it confirmed.
    fn confirmed_after(keys: &'static str, cx: &mut TestAppContext) -> bool {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(cx);
        });
        let (_, cx) = cx.add_window_view(|window, cx| {
            let host = cx.new(|_| Host);
            gpui_kit::component::Root::new(host, window, cx)
        });
        let confirmed = Rc::new(Cell::new(false));
        let seen = confirmed.clone();
        cx.update(|window, cx| {
            let confirmation = Confirmation {
                title: "Apply fan curve".into(),
                changes: vec!["Point 2: 40 % -> 60 %".into()],
                action: "Apply fan curve".into(),
                destructive: false,
            };
            confirm(confirmation, move |_, _| seen.set(true), window, cx);
        });
        cx.run_until_parked();
        assert!(cx.update(|window, cx| window.has_active_dialog(cx)));
        // A focused button clicks on key up, so each press needs both halves.
        for key in keys.split(' ') {
            cx.simulate_keystrokes(key);
            let Ok(keystroke) = Keystroke::parse(key) else {
                panic!("{key} is not a keystroke");
            };
            cx.simulate_event(KeyUpEvent { keystroke });
        }
        cx.run_until_parked();
        confirmed.get()
    }

    #[gpui_kit::test]
    fn enter_on_the_initial_focus_does_not_confirm(cx: &mut TestAppContext) {
        assert!(!confirmed_after("enter", cx));
    }

    #[gpui_kit::test]
    fn escape_does_not_confirm(cx: &mut TestAppContext) {
        assert!(!confirmed_after("escape", cx));
    }

    #[gpui_kit::test]
    fn activating_the_action_button_confirms(cx: &mut TestAppContext) {
        assert!(confirmed_after("tab enter", cx));
    }
}
