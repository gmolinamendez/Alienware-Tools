//! The dialog that turns cooling control on.

use gpui_kit::{App, Window};

use crate::components::confirm::{Confirmation, confirm};
use crate::service::{Request, send};

const ACTION: &str = "Enable cooling control";

/// What the user agrees to. Turning control on writes nothing by itself.
const TERMS: [&str; 3] = [
    "Nothing changes until you apply something.",
    "Turning control off or closing the app gives the fans back to the computer, and says so if \
     it cannot.",
    "Choose a normal power mode before manual fans or curves.",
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
