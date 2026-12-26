use gpui_kit::assets::IconName;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::prelude::*;
use gpui_kit::{App, SharedString, div};

use crate::theme::{self, size::*};

/// Which write domains are enabled for this session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Domains {
    pub cooling: bool,
    pub lighting: bool,
    pub system: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlState {
    ReadOnly,
    Enabled(Domains),
}

impl ControlState {
    pub fn label(self) -> SharedString {
        let Self::Enabled(domains) = self else {
            return "Read-only".into();
        };
        let names: Vec<&str> = [
            (domains.cooling, "cooling"),
            (domains.lighting, "lighting"),
            (domains.system, "system"),
        ]
        .into_iter()
        .filter_map(|(enabled, name)| enabled.then_some(name))
        .collect();
        if names.is_empty() {
            "Read-only".into()
        } else {
            format!("Control: {}", names.join(", ")).into()
        }
    }
}

pub fn status_pill(state: ControlState, cx: &App) -> impl IntoElement {
    let label = state.label();
    let read_only = label.as_ref() == "Read-only";
    let (icon, color, hint) = if read_only {
        (
            IconName::Lock,
            cx.theme().foreground,
            "Nothing is written to hardware.",
        )
    } else {
        (
            IconName::LockOpen,
            theme::tokens(cx).write_fg,
            "Changes in these areas are written to hardware.",
        )
    };
    div()
        .id("control-state")
        .flex()
        .items_center()
        .gap(SPACE_1)
        .px(SPACE_2)
        .rounded_full()
        .border_1()
        .border_color(cx.theme().input)
        .text_color(color)
        .child(Icon::new(icon).size(SPACE_3))
        .child(label)
        .tooltip(move |window, cx| Tooltip::new(hint).build(window, cx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_names_only_enabled_domains() {
        let domains = Domains {
            cooling: true,
            system: true,
            ..Domains::default()
        };
        assert_eq!(
            ControlState::Enabled(domains).label().as_ref(),
            "Control: cooling, system"
        );
        assert_eq!(
            ControlState::Enabled(Domains::default()).label().as_ref(),
            "Read-only"
        );
        assert_eq!(ControlState::ReadOnly.label().as_ref(), "Read-only");
    }
}
