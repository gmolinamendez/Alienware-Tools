use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{App, SharedString};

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
    /// Fan control is off. The lights have their own confirmation.
    Off,
    Starting,
    Enabled(Domains),
    Stopping,
    /// Manual fan mode could not be left.
    Stuck,
}

const OFF: &str = "Fan control off";

impl ControlState {
    /// Nothing is enabled.
    fn is_off(self) -> bool {
        match self {
            Self::Off => true,
            Self::Enabled(domains) => domains == Domains::default(),
            Self::Starting | Self::Stopping | Self::Stuck => false,
        }
    }

    pub fn label(self) -> SharedString {
        if self.is_off() {
            return OFF.into();
        }
        let domains = match self {
            Self::Off => return OFF.into(),
            Self::Starting => return "Turning control on…".into(),
            Self::Stopping => return "Turning control off…".into(),
            Self::Stuck => return "Manual fan mode stuck".into(),
            Self::Enabled(domains) => domains,
        };
        let names: Vec<&str> = [
            (domains.cooling, "cooling"),
            (domains.lighting, "lighting"),
            (domains.system, "system"),
        ]
        .into_iter()
        .filter_map(|(enabled, name)| enabled.then_some(name))
        .collect();
        format!("Control: {}", names.join(", ")).into()
    }
}

/// A button, so that it can open the control popover.
pub fn status_pill(state: ControlState, cx: &App) -> Button {
    let label = state.label();
    let (icon, color, hint) = if state == ControlState::Stuck {
        (
            IconName::TriangleAlert,
            cx.theme().danger,
            "The fans may be low. Open for what to do.",
        )
    } else if state.is_off() {
        (
            IconName::Lock,
            cx.theme().foreground,
            "The app does not change fans or power mode.",
        )
    } else {
        (
            IconName::LockOpen,
            theme::tokens(cx).write_fg,
            "Changes in these areas are written to hardware.",
        )
    };
    Button::new("control-state")
        .xsmall()
        .rounded(SPACE_6)
        .border_1()
        .border_color(cx.theme().input)
        .text_color(color)
        .icon(Icon::new(icon).size(SPACE_3))
        .label(label)
        .tooltip(hint)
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
            "Fan control off"
        );
        assert_eq!(ControlState::Off.label().as_ref(), "Fan control off");
    }
}
