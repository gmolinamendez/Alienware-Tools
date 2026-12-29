//! One file per page. Page authors edit only their own file.

mod age;
mod fans;
mod lighting;
mod overview;
mod profiles;
mod sensors;
mod settings;

use gpui_kit::prelude::*;
use gpui_kit::{AnyView, App, Window};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageId {
    Overview,
    Fans,
    Lighting,
    Profiles,
    Settings,
}

impl PageId {
    /// In tab order; the position is the tab index.
    pub const ALL: [Self; 5] = [
        Self::Overview,
        Self::Fans,
        Self::Lighting,
        Self::Profiles,
        Self::Settings,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Fans => "Fans",
            Self::Lighting => "Lighting",
            Self::Profiles => "Profiles",
            Self::Settings => "Settings",
        }
    }

    pub fn build(self, window: &mut Window, cx: &mut App) -> AnyView {
        match self {
            Self::Overview => cx.new(|cx| overview::Page::new(window, cx)).into(),
            Self::Fans => cx.new(|cx| fans::Page::new(window, cx)).into(),
            Self::Lighting => cx.new(|cx| lighting::Page::new(window, cx)).into(),
            Self::Profiles => cx.new(|cx| profiles::Page::new(window, cx)).into(),
            Self::Settings => cx.new(|cx| settings::Page::new(window, cx)).into(),
        }
    }
}
