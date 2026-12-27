//! Power mode picker: one card per mode, with a plain name, a one-line
//! description and three estimated ratings. Read-only: it shows modes and
//! marks the current one, and never applies anything.
//!
//! Modes are matched by raw firmware ID, never by list position. Ratings are
//! estimates, marked as such, and an unknown level gets no rating at all.

use alien_core::PowerMode;
use gpui_kit::assets::IconName;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::{ActiveTheme as _, ElementExt as _, Icon};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, ElementId, FontWeight, Pixels, Role, SharedString, Window, div, px};

use super::explain::{Area, explain};
use super::explanations;
use super::reveal::Reveal;
use crate::theme::{self, size::*};

const COLUMNS: u16 = 4;
/// Wide enough for "Performance", so the bars of a card line up.
const RATING_LABEL_WIDTH: Pixels = px(80.);

/// A rating from 1 to 5.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Score(u8);

impl Score {
    pub const MAX: u8 = 5;

    /// `None` outside 1 to 5, so a rating can never be made up by accident.
    pub fn new(value: u8) -> Option<Self> {
        (1..=Self::MAX).contains(&value).then_some(Self(value))
    }

    pub fn get(self) -> u8 {
        self.0
    }

    fn percent(self) -> f32 {
        f32::from(self.0) * 100. / f32::from(Self::MAX)
    }
}

/// The three estimated ratings of one mode. For all three, 5 is the highest
/// intensity: loudest fans, fastest performance and hottest temperatures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scores {
    pub noise: Score,
    pub performance: Score,
    pub heat: Score,
}

impl Scores {
    pub fn new(noise: u8, performance: u8, heat: u8) -> Option<Self> {
        Some(Self {
            noise: Score::new(noise)?,
            performance: Score::new(performance)?,
            heat: Score::new(heat)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ratings {
    /// Rated by the app, not measured on this machine.
    Estimated(Scores),
    /// The app has no estimate for this level.
    UnknownLevel,
    /// Manual mode: noise and speed follow the user's curve, so there is
    /// nothing to rate.
    FollowsCurve,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PowerModeOption {
    pub raw: u8,
    pub plain_name: SharedString,
    pub description: SharedString,
    /// The level reported by the machine, kept visible in small text.
    pub original_level: SharedString,
    pub ratings: Ratings,
}

type KnownEntry = (u8, &'static str, &'static str, &'static str, (u8, u8, u8));

/// Known firmware mode codes from the Linux `alienware-wmi-wmax` driver table,
/// with provisional estimated Noise / Performance / Heat scores.
const KNOWN_MODES: [KnownEntry; 7] = [
    (
        160,
        "Balanced",
        "Everyday balance of speed and noise.",
        "Level 160",
        (3, 3, 3),
    ),
    (
        161,
        "Balanced Performance",
        "Higher sustained speed with moderate noise.",
        "Level 161",
        (3, 4, 4),
    ),
    (
        162,
        "Cool",
        "Lower temperatures and quieter fans.",
        "Level 162",
        (2, 2, 2),
    ),
    (
        163,
        "Quiet",
        "Lowest fan noise for light tasks.",
        "Level 163",
        (1, 2, 2),
    ),
    (
        164,
        "Performance",
        "High power limits with louder fans.",
        "Level 164",
        (4, 4, 4),
    ),
    (
        165,
        "Low Power",
        "Lowest power limits to save energy.",
        "Level 165",
        (1, 1, 1),
    ),
    (
        PowerMode::G_MODE_RAW,
        "Max (G-Mode)",
        "Maximum fans and performance.",
        "G-Mode (171)",
        (5, 5, 4),
    ),
];

impl PowerModeOption {
    /// Looks up a mode strictly by its raw firmware ID, never by list position.
    pub fn from_raw(raw: u8) -> Self {
        if raw == PowerMode::MANUAL_RAW {
            return Self {
                raw,
                plain_name: "Manual".into(),
                description: "Fans follow your curve.".into(),
                original_level: "Manual (0)".into(),
                ratings: Ratings::FollowsCurve,
            };
        }
        if let Some(&(_, plain, desc, level, (n, p, h))) =
            KNOWN_MODES.iter().find(|&&(id, ..)| id == raw)
        {
            let ratings = Scores::new(n, p, h).map_or(Ratings::UnknownLevel, Ratings::Estimated);
            return Self {
                raw,
                plain_name: plain.into(),
                description: desc.into(),
                original_level: level.into(),
                ratings,
            };
        }
        let level = SharedString::from(format!("Level {raw}"));
        Self {
            raw,
            plain_name: level.clone(),
            description: "No description for this level.".into(),
            original_level: level,
            ratings: Ratings::UnknownLevel,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct RatingRow {
    label: &'static str,
    explanation: &'static str,
    /// "3 of 5".
    value: String,
    /// "Noise 3 of 5", for a screen reader.
    text: String,
    percent: f32,
}

/// What a screen reader says for a card.
fn card_label(mode: &PowerModeOption, current: bool) -> SharedString {
    if current {
        format!("{}, current power mode", mode.plain_name).into()
    } else {
        mode.plain_name.clone()
    }
}

fn rating_rows(ratings: &Ratings) -> Option<[RatingRow; 3]> {
    let Ratings::Estimated(scores) = ratings else {
        return None;
    };
    let row = |label: &'static str, explanation: &'static str, score: Score| RatingRow {
        label,
        explanation,
        value: format!("{} of {}", score.get(), Score::MAX),
        text: format!("{label} {} of {}", score.get(), Score::MAX),
        percent: score.percent(),
    };
    Some([
        row("Noise", explanations::rating::NOISE, scores.noise),
        row(
            "Performance",
            explanations::rating::PERFORMANCE,
            scores.performance,
        ),
        row("Heat", explanations::rating::HEAT, scores.heat),
    ])
}

/// Modes in a grid of four columns, so eight fit the minimum window. `selected` is the index of the current mode, if the
/// machine reported one.
pub fn power_mode_picker(
    modes: &[PowerModeOption],
    selected: Option<usize>,
    reveal: &Reveal,
) -> impl IntoElement {
    div()
        .grid()
        .grid_cols(COLUMNS)
        .gap(SPACE_2)
        .children(modes.iter().enumerate().map(|(index, mode)| {
            div().min_w_0().child(ModeCard {
                index,
                mode: mode.clone(),
                current: selected == Some(index),
                reveal: reveal.clone(),
            })
        }))
}

#[derive(gpui_kit::IntoElement)]
struct ModeCard {
    index: usize,
    mode: PowerModeOption,
    current: bool,
    reveal: Reveal,
}

impl RenderOnce for ModeCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // The explanation of the header stays clear of the whole card.
        let area = window
            .use_keyed_state(("power-mode-area", self.index), cx, |_, _| Area::default())
            .read(cx)
            .clone();
        let card = mode_card(self.index, &self.mode, self.current, area, cx);
        self.reveal
            .block(("reveal-mode", self.index), window, cx)
            .h_full()
            .child(card)
    }
}

/// What the mode does, and the level the machine calls it by.
fn intro_explanation(mode: &PowerModeOption) -> SharedString {
    let text = explanations::power_mode(mode.raw);
    format!("{text} Original level: {}.", mode.original_level).into()
}

/// The name and description, which explain the mode.
fn card_intro(mode: &PowerModeOption, current: bool, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(SPACE_2)
        .child(card_header(&mode.plain_name, current, cx))
        .child(
            div()
                .text_size(TYPE_LABEL)
                .text_color(cx.theme().muted_foreground)
                .child(mode.description.clone()),
        )
}

fn mode_card(
    index: usize,
    mode: &PowerModeOption,
    current: bool,
    area: Area,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let body = match rating_rows(&mode.ratings) {
        Some(rows) => estimated_rows(index, &mode.plain_name, rows, cx).into_any_element(),
        None => div()
            .text_color(theme.muted_foreground)
            .child(match mode.ratings {
                Ratings::FollowsCurve => "Depends on your fan curve",
                _ => "No rating for this level",
            })
            .into_any_element(),
    };
    div()
        .id(("power-mode", index))
        .role(Role::Group)
        .aria_label(card_label(mode, current))
        .h_full()
        .flex()
        .flex_col()
        .gap(SPACE_2)
        .p(SPACE_3)
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(if current { theme.primary } else { theme.border })
        .bg(theme.group_box)
        .child(
            explain(
                ("explain-mode", index),
                mode.plain_name.clone(),
                intro_explanation(mode),
                card_intro(mode, current, cx),
            )
            .tab_stop()
            .above()
            .clear_of(area.clone()),
        )
        .child(body)
        .on_prepaint(move |bounds, _, _| area.set(bounds))
}

fn card_header(plain_name: &SharedString, current: bool, cx: &App) -> impl IntoElement {
    let primary = cx.theme().primary;
    div()
        .flex()
        .items_start()
        .gap(SPACE_2)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .font_weight(FontWeight::SEMIBOLD)
                .child(plain_name.clone()),
        )
        // A word and an icon, never the border colour alone.
        .when(current, |header| {
            header.child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(SPACE_1)
                    .text_size(TYPE_LABEL)
                    .text_color(primary)
                    .child(Icon::new(IconName::Check).size(SPACE_3))
                    .child("Current"),
            )
        })
}

fn estimated_rows(
    index: usize,
    mode_name: &SharedString,
    rows: [RatingRow; 3],
    cx: &App,
) -> impl IntoElement {
    let mode_name = mode_name.clone();
    let progress = cx.theme().progress_bar;
    div()
        .flex()
        .flex_col()
        .gap(SPACE_1)
        .child(
            div()
                .text_size(TYPE_LABEL)
                .text_color(theme::tokens(cx).text_faint)
                .child("Estimated"),
        )
        .children(rows.into_iter().map(move |row| {
            let id = SharedString::from(format!("power-mode-{index}-{}", row.label));
            let spoken = SharedString::from(format!("{mode_name}: {}", row.text));
            // One line: name, bar, "3 of 5".
            let bar = div()
                .flex()
                .items_center()
                .gap(SPACE_2)
                .text_size(TYPE_LABEL)
                .child(div().w(RATING_LABEL_WIDTH).flex_shrink_0().child(row.label))
                .child(
                    div().flex_1().min_w_0().child(
                        Progress::new(id.clone())
                            .h(METER_HEIGHT)
                            .color(progress)
                            .value(row.percent)
                            .accessibility_label(spoken.clone()),
                    ),
                )
                .child(div().flex_shrink_0().child(row.value));
            explain(
                (ElementId::from(id), "explain"),
                spoken,
                row.explanation,
                bar,
            )
            .tab_stop()
        }))
}

/// The modes reported for the owner's machine (Manual, 160 to 164, G-Mode),
/// used as a sample list: the backend can only count the modes so far.
pub fn sample_modes() -> Vec<PowerModeOption> {
    [
        PowerMode::MANUAL_RAW,
        160,
        161,
        162,
        163,
        164,
        PowerMode::G_MODE_RAW,
    ]
    .into_iter()
    .map(PowerModeOption::from_raw)
    .collect()
}

#[cfg(test)]
mod tests;
