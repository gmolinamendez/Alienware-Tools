//! The present power mode, with a plain name, a one-line description and three
//! estimated ratings. Read-only: nothing here can be pressed.
//!
//! Modes are matched by raw firmware ID, never by list position. Ratings are
//! estimates, marked as such, and an unknown level gets no rating at all.

use alien_core::PowerMode;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::progress::Progress;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Div, ElementId, FontWeight, Pixels, Role, SharedString, div, px};

use super::explain::explain;
use super::explanations;
use crate::theme::{self, size::*};

const UNKNOWN_MODE: &str = "The computer did not say which power mode it is in.";
const CHANGE_ON_FANS: &str = "Change it on Fans.";
/// The name and sentence wrap above the bars when there is no room beside them.
const INTRO_MIN_WIDTH: Pixels = px(240.);
const RATINGS_WIDTH: Pixels = px(360.);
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

/// What a screen reader calls the whole group.
fn group_label(mode: &PowerModeOption) -> SharedString {
    format!("Current power mode: {}", mode.plain_name).into()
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

/// What the mode does, and the level the machine calls it by.
fn intro_explanation(mode: &PowerModeOption) -> SharedString {
    let text = explanations::power_mode(mode.raw);
    format!("{text} Original level: {}.", mode.original_level).into()
}

/// The name and description, which explain the mode.
fn intro(mode: &PowerModeOption, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(SPACE_2)
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(mode.plain_name.clone()),
        )
        .child(
            div()
                .text_size(TYPE_LABEL)
                .text_color(cx.theme().muted_foreground)
                .child(mode.description.clone()),
        )
}

/// The mode the computer is in, or that it did not say, and where to change it.
pub fn present_mode(mode: Option<&PowerModeOption>, cx: &App) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    let shown = match mode {
        Some(mode) => mode_details(mode, cx).into_any_element(),
        None => div().child(UNKNOWN_MODE).into_any_element(),
    };
    div()
        .flex()
        .flex_col()
        .gap(SPACE_3)
        .child(shown)
        .child(div().text_color(muted).child(CHANGE_ON_FANS))
        .into_any_element()
}

fn mode_details(mode: &PowerModeOption, cx: &App) -> impl IntoElement + use<> {
    let ratings = match rating_rows(&mode.ratings) {
        Some(rows) => estimated_rows(&mode.plain_name, rows, cx).into_any_element(),
        None => div()
            .text_color(cx.theme().muted_foreground)
            .child(match mode.ratings {
                Ratings::FollowsCurve => "Depends on your fan curve",
                _ => "No rating for this level",
            })
            .into_any_element(),
    };
    let explained = explain(
        "explain-mode",
        mode.plain_name.clone(),
        intro_explanation(mode),
        intro(mode, cx),
    )
    .tab_stop()
    .above();
    div()
        .id("present-power-mode")
        .role(Role::Group)
        .aria_label(group_label(mode))
        .flex()
        .flex_wrap()
        .gap(SPACE_5)
        .child(div().flex_1().min_w(INTRO_MIN_WIDTH).child(explained))
        .child(div().w(RATINGS_WIDTH).child(ratings))
}

fn estimated_rows(mode_name: &SharedString, rows: [RatingRow; 3], cx: &App) -> impl IntoElement {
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
            let id = SharedString::from(format!("power-mode-{}", row.label));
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

#[cfg(test)]
mod tests;
