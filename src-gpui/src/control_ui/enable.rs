//! The dialog that turns cooling control on.

use gpui_kit::{App, Window};

use crate::components::confirm::{Confirmation, confirm};
use crate::service::{Request, send};

const ACTION: &str = "Enable cooling control";

/// What the user agrees to. Turning control on writes nothing by itself.
const TERMS: [&str; 4] = [
    "Nothing changes until you apply something.",
    "TCC and XMP are never written by turning control on. Each one asks first.",
    "Turning control off or closing the app leaves manual fan mode and resets fan boost, and says \
     so if it cannot. The previous power mode is restored if that setting is on. CPU boost mode \
     goes back to what it was, unless something else changed it.",
    "Before using manual fan control, choose a normal power mode. The app returns to it when you \
     turn control off.",
];

pub(super) fn open(window: &mut Window, cx: &mut App) {
    let confirmation = Confirmation {
        title: ACTION.into(),
        changes: TERMS.map(Into::into).to_vec(),
        action: ACTION.into(),
        destructive: false,
    };
    confirm(
        confirmation,
        |_, cx| send(Request::EnableControl, cx),
        window,
        cx,
    );
}
