//! Design tokens from `docs/architecture/ui-design-system.md`, section 2.

use gpui_kit::component::{ActiveTheme as _, Theme, ThemeRegistry};
use gpui_kit::{App, Global, Hsla, Pixels, px, rgb};

const THEME_SET: &str = include_str!("theme.json");
const THEME_NAME: &str = "Alien Dark";
const LIST_ACTIVE: u32 = 0x163532;

/// Fixed sizes. Kept in `px` because the window rem size is the 14 px font
/// size, which would shrink rem-based library sizes.
pub mod size {
    use super::{Pixels, px};

    pub const SPACE_1: Pixels = px(4.);
    pub const SPACE_2: Pixels = px(8.);
    pub const SPACE_3: Pixels = px(12.);
    pub const SPACE_4: Pixels = px(16.);
    pub const SPACE_5: Pixels = px(24.);
    pub const SPACE_6: Pixels = px(32.);
    pub const CONTROL_HEIGHT: Pixels = px(32.);
    pub const TITLE_BAR_HEIGHT: Pixels = px(40.);
    pub const TAB_BAR_HEIGHT: Pixels = px(44.);
    pub const STATUS_BAR_HEIGHT: Pixels = px(28.);
    pub const BANNER_HEIGHT: Pixels = px(40.);
    pub const WINDOW_WIDTH: Pixels = px(1280.);
    pub const WINDOW_HEIGHT: Pixels = px(720.);
    pub const WINDOW_MIN_WIDTH: Pixels = px(1024.);
    pub const WINDOW_MIN_HEIGHT: Pixels = px(640.);
    /// At this window width and above, pages use the wide spacing.
    pub const WIDE_WINDOW: Pixels = px(1920.);
    pub const TYPE_LABEL: Pixels = px(12.);
    pub const TYPE_TITLE: Pixels = px(18.);
    pub const TYPE_DISPLAY: Pixels = px(30.);
    pub const TYPE_DISPLAY_LINE: Pixels = px(36.);
    pub const FOCUS_RING: Pixels = px(2.);
    /// Widest text of an explanation shown on hover and focus.
    pub const EXPLANATION_WIDTH: Pixels = px(280.);
    pub const DIALOG_WIDTH: Pixels = px(480.);
    pub const ICON_LARGE: Pixels = px(32.);
    pub const METER_HEIGHT: Pixels = px(6.);
    pub const SPARKLINE_STROKE: Pixels = px(1.5);
    pub const APPLIED_TICK_WIDTH: Pixels = px(2.);
    pub const NUMBER_INPUT_WIDTH: Pixels = px(72.);
    pub const SKELETON_SHORT: Pixels = px(160.);
}

/// Colours the library theme has no field for.
#[derive(Clone, Copy)]
pub struct AlienTokens {
    pub text_faint: Hsla,
    pub series_cpu: Hsla,
    pub series_gpu: Hsla,
    pub series_memory: Hsla,
    pub series_board: Hsla,
    pub write_bg: Hsla,
    pub write_fg: Hsla,
    pub danger_bg: Hsla,
}

impl Global for AlienTokens {}

impl AlienTokens {
    fn new() -> Self {
        Self {
            text_faint: rgb(0x8B96A0).into(),
            series_cpu: rgb(0x3CCFC0).into(),
            series_gpu: rgb(0xB79CFF).into(),
            series_memory: rgb(0xF2B84B).into(),
            series_board: rgb(0x6CB6FF).into(),
            write_bg: rgb(0x3A2E14).into(),
            write_fg: rgb(0xF2B84B).into(),
            danger_bg: rgb(0x3A1A1F).into(),
        }
    }
}

pub fn tokens(cx: &App) -> AlienTokens {
    *cx.global::<AlienTokens>()
}

/// Call once, after `gpui_kit::init`. Never follow the system appearance:
/// the app is dark only.
pub fn init(cx: &mut App) {
    cx.set_global(AlienTokens::new());
    if let Err(error) = ThemeRegistry::global_mut(cx).load_themes_from_str(THEME_SET) {
        eprintln!("Theme could not be read, using library defaults: {error}");
        return;
    }
    let Some(config) = ThemeRegistry::global(cx).themes().get(THEME_NAME).cloned() else {
        eprintln!("Theme {THEME_NAME} is missing, using library defaults");
        return;
    };
    Theme::update(cx, |theme| {
        theme.apply_config(&config);
        // The library caps this fill at 20 % alpha; the design wants it solid.
        theme.list_active = rgb(LIST_ACTIVE).into();
    });
    debug_assert!(cx.theme().is_dark());
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::TestAppContext;

    #[gpui_kit::test]
    fn design_values_reach_the_library_theme(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            init(cx);
            let theme = cx.theme();
            let color = |hex| Hsla::from(rgb(hex));
            assert!(theme.is_dark());
            assert_eq!(theme.font_size, px(14.));
            assert_eq!(theme.background, color(0x111417));
            assert_eq!(theme.primary, color(0x3CCFC0));
            assert_eq!(theme.input, color(0x6F7B86));
            assert_eq!(theme.tab_active_foreground, color(0xE8ECEF));
            assert_eq!(theme.list_active, color(0x163532));
            assert_eq!(theme.button_danger, color(0xFF7B86));
        });
    }
}
