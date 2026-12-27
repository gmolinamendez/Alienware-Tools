//! Power mode picker: one card per mode, with a plain name, a one-line
//! description and three estimated ratings. Read-only: it shows modes and
//! marks the current one, and never applies anything.
//!
//! Modes are matched by raw firmware ID, never by list position. Ratings are
//! estimates, marked as such, and an unknown level gets no rating at all.

use alien_core::PowerMode;
use gpui_kit::assets::IconName;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::prelude::*;
use gpui_kit::{App, FontWeight, Role, SharedString, div};

use crate::theme::{self, size::*};

const COLUMNS: u16 = 4;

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
    let row = |label: &'static str, score: Score| RatingRow {
        label,
        text: format!("{label} {} of {}", score.get(), Score::MAX),
        percent: score.percent(),
    };
    Some([
        row("Noise", scores.noise),
        row("Performance", scores.performance),
        row("Heat", scores.heat),
    ])
}

/// Modes in a grid of four columns, so eight fit the minimum window. `selected` is the index of the current mode, if the
/// machine reported one.
pub fn power_mode_picker(
    modes: &[PowerModeOption],
    selected: Option<usize>,
    cx: &App,
) -> impl IntoElement {
    div()
        .grid()
        .grid_cols(COLUMNS)
        .gap(SPACE_2)
        .children(modes.iter().enumerate().map(|(index, mode)| {
            div()
                .min_w_0()
                .child(mode_card(index, mode, selected == Some(index), cx))
        }))
}

fn mode_card(index: usize, mode: &PowerModeOption, current: bool, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let faint = theme::tokens(cx).text_faint;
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
        .child(card_header(&mode.plain_name, current, cx))
        .child(
            div()
                .text_size(TYPE_LABEL)
                .text_color(theme.muted_foreground)
                .child(mode.description.clone()),
        )
        .child(body)
        .child(
            div()
                .mt_auto()
                .text_size(TYPE_LABEL)
                .text_color(faint)
                .child(format!("Original level: {}", mode.original_level)),
        )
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
    let theme = cx.theme();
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
            let text = SharedString::from(row.text);
            div()
                .flex()
                .flex_col()
                .gap(SPACE_1)
                .child(div().text_size(TYPE_LABEL).child(text))
                .child(
                    Progress::new(id)
                        .h(METER_HEIGHT)
                        .color(theme.progress_bar)
                        .value(row.percent)
                        .accessibility_label(spoken),
                )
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
mod tests {
    use super::*;

    #[test]
    fn scores_outside_one_to_five_are_refused() {
        assert_eq!(Score::new(0), None);
        assert_eq!(Score::new(6), None);
        assert_eq!(Score::new(1).map(Score::get), Some(1));
        assert_eq!(Score::new(5).map(Score::get), Some(5));
        assert_eq!(Scores::new(3, 0, 3), None);
    }

    #[test]
    fn known_id_maps_to_real_name_and_estimated_heat_rows() {
        let quiet = PowerModeOption::from_raw(163);
        assert_eq!(quiet.plain_name.as_ref(), "Quiet");
        assert_eq!(quiet.original_level.as_ref(), "Level 163");
        assert_eq!(quiet.ratings, Ratings::Estimated(scores(1, 2, 2)));
        let texts: Vec<String> = rating_rows(&quiet.ratings)
            .into_iter()
            .flatten()
            .map(|row| row.text)
            .collect();
        assert_eq!(texts, ["Noise 1 of 5", "Performance 2 of 5", "Heat 2 of 5"]);
    }

    #[test]
    fn unknown_id_keeps_level_name_and_has_no_ratings() {
        let unknown = PowerModeOption::from_raw(200);
        assert_eq!(unknown.plain_name.as_ref(), "Level 200");
        assert_eq!(unknown.original_level.as_ref(), "Level 200");
        assert_eq!(unknown.ratings, Ratings::UnknownLevel);
        assert_eq!(rating_rows(&unknown.ratings), None);
    }

    #[test]
    fn g_mode_is_single_max_card_and_ids_ignore_list_order() {
        let modes: Vec<PowerModeOption> = [PowerMode::G_MODE_RAW, 160]
            .into_iter()
            .map(PowerModeOption::from_raw)
            .collect();
        assert_eq!(modes[0].plain_name.as_ref(), "Max (G-Mode)");
        assert_eq!(
            modes[0].description.as_ref(),
            "Maximum fans and performance."
        );
        assert_eq!(modes[0].ratings, Ratings::Estimated(scores(5, 5, 4)));
        assert_eq!(modes[1].plain_name.as_ref(), "Balanced");
        assert_eq!(modes[1].ratings, Ratings::Estimated(scores(3, 3, 3)));
    }

    #[test]
    fn sample_data_is_the_owner_reported_list() {
        let ids: Vec<u8> = sample_modes().iter().map(|mode| mode.raw).collect();
        assert_eq!(ids, [0, 160, 161, 162, 163, 164, PowerMode::G_MODE_RAW]);
    }

    #[test]
    fn raw_zero_is_manual_and_never_rated() {
        let manual = PowerModeOption::from_raw(PowerMode::MANUAL_RAW);
        assert_eq!(manual.plain_name.as_ref(), "Manual");
        assert_eq!(rating_rows(&manual.ratings), None);
    }

    #[test]
    fn id_165_is_low_power_with_the_lowest_estimate() {
        let low = PowerModeOption::from_raw(165);
        assert_eq!(low.plain_name.as_ref(), "Low Power");
        assert_eq!(low.ratings, Ratings::Estimated(scores(1, 1, 1)));
    }

    #[test]
    fn screen_reader_label_names_the_mode_and_marks_the_current_one() {
        let quiet = PowerModeOption::from_raw(163);
        assert_eq!(card_label(&quiet, false).as_ref(), "Quiet");
        assert_eq!(
            card_label(&quiet, true).as_ref(),
            "Quiet, current power mode"
        );
    }

    fn scores(noise: u8, performance: u8, heat: u8) -> Scores {
        match Scores::new(noise, performance, heat) {
            Some(scores) => scores,
            None => unreachable!("test scores are in 1..=5"),
        }
    }
}
