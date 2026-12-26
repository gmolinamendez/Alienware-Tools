//! Power mode picker: one card per mode, with a plain name, a one-line
//! description and three estimated ratings. Read-only: it shows modes and
//! marks the current one, and never applies anything.
//!
//! The machine reports a level name such as "Level 160 (a0)", not what it
//! means. Ratings are estimates, shown as such, and a level the app has no
//! estimate for gets no rating at all.

use gpui_kit::assets::IconName;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::prelude::*;
use gpui_kit::{App, FontWeight, SharedString, div};

use crate::theme::{self, size::*};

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

/// The three ratings of one mode. For all three, higher is better: a high
/// noise rating means quiet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scores {
    pub noise: Score,
    pub performance: Score,
    pub battery: Score,
}

impl Scores {
    pub fn new(noise: u8, performance: u8, battery: u8) -> Option<Self> {
        Some(Self {
            noise: Score::new(noise)?,
            performance: Score::new(performance)?,
            battery: Score::new(battery)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ratings {
    /// Rated by the app, not measured on this machine.
    Estimated(Scores),
    /// The app has no estimate for this level.
    UnknownLevel,
    /// Max: the ratings are not ready yet.
    NotAvailableYet,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PowerModeOption {
    pub plain_name: SharedString,
    pub description: SharedString,
    /// The name the machine reported, shown in small text.
    pub original_level: SharedString,
    pub ratings: Ratings,
}

/// One bar row: the label, the text beside it and how full the bar is.
#[derive(Clone, Debug, PartialEq)]
struct RatingRow {
    label: &'static str,
    text: String,
    percent: f32,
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
        row("Battery", scores.battery),
    ])
}

/// Modes side by side. `selected` is the index of the current mode, if the
/// machine reported one.
pub fn power_mode_picker(
    modes: &[PowerModeOption],
    selected: Option<usize>,
    cx: &App,
) -> impl IntoElement {
    div()
        .flex()
        .gap(SPACE_3)
        .children(modes.iter().enumerate().map(|(index, mode)| {
            div()
                .flex_1()
                .min_w_0()
                .child(mode_card(index, mode, selected == Some(index), cx))
        }))
}

fn mode_card(index: usize, mode: &PowerModeOption, current: bool, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let faint = theme::tokens(cx).text_faint;
    let rows = rating_rows(&mode.ratings);
    div()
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
            div()
                .flex()
                .items_center()
                .gap(SPACE_2)
                .child(
                    div()
                        .flex_1()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(mode.plain_name.clone()),
                )
                // A word and an icon, never the border colour alone.
                .when(current, |header| {
                    header.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(SPACE_1)
                            .text_size(TYPE_LABEL)
                            .text_color(theme.primary)
                            .child(Icon::new(IconName::Check).size(SPACE_3))
                            .child("Current"),
                    )
                }),
        )
        .child(
            div()
                .text_size(TYPE_LABEL)
                .text_color(theme.muted_foreground)
                .child(mode.description.clone()),
        )
        .child(match rows {
            Some(rows) => estimated_rows(index, rows, cx).into_any_element(),
            None => no_ratings(&mode.ratings, cx).into_any_element(),
        })
        .child(
            div()
                .mt_auto()
                .text_size(TYPE_LABEL)
                .text_color(faint)
                .child(format!("Original level: {}", mode.original_level)),
        )
}

fn estimated_rows(index: usize, rows: [RatingRow; 3], cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .flex()
        .flex_col()
        .gap(SPACE_2)
        .child(
            div()
                .text_size(TYPE_LABEL)
                .text_color(theme::tokens(cx).text_faint)
                .child("Estimated"),
        )
        .children(rows.into_iter().map(move |row| {
            let id = SharedString::from(format!("power-mode-{index}-{}", row.label));
            let text = SharedString::from(row.text);
            div()
                .flex()
                .flex_col()
                .gap(SPACE_1)
                .child(div().child(text.clone()))
                .child(
                    Progress::new(id)
                        .h(METER_HEIGHT)
                        .color(theme.progress_bar)
                        .value(row.percent)
                        .accessibility_label(text),
                )
        }))
}

fn no_ratings(ratings: &Ratings, cx: &App) -> impl IntoElement {
    let text = match ratings {
        Ratings::NotAvailableYet => "Not available yet",
        Ratings::UnknownLevel | Ratings::Estimated(_) => "No rating for this level",
    };
    div().text_color(cx.theme().muted_foreground).child(text)
}

/// Made-up modes for the gallery and the Overview placeholder. Nothing here
/// came from a machine, and the levels are not real firmware codes.
pub fn sample_modes() -> Vec<PowerModeOption> {
    let estimated = |noise, performance, battery| {
        Scores::new(noise, performance, battery).map_or(Ratings::UnknownLevel, Ratings::Estimated)
    };
    let mode = |plain: &'static str, description: &'static str, level: &'static str, ratings| {
        PowerModeOption {
            plain_name: plain.into(),
            description: description.into(),
            original_level: level.into(),
            ratings,
        }
    };
    vec![
        mode(
            "Quiet",
            "Slow fans, low heat.",
            "Level 1 (sample)",
            estimated(5, 2, 4),
        ),
        mode(
            "Balanced",
            "A mix for everyday use.",
            "Level 2 (sample)",
            estimated(4, 3, 3),
        ),
        mode(
            "Performance",
            "Faster, louder, warmer.",
            "Level 3 (sample)",
            estimated(2, 5, 1),
        ),
        mode(
            "Power state 4",
            "No description for this level.",
            "Level 4 (sample)",
            Ratings::UnknownLevel,
        ),
        mode(
            "Max",
            "Full speed.",
            "Max (sample)",
            Ratings::NotAvailableYet,
        ),
    ]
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
    fn estimated_rows_read_n_of_5() {
        let ratings = Ratings::Estimated(Scores::new(4, 2, 5).expect_scores());
        let texts: Vec<String> = rating_rows(&ratings)
            .into_iter()
            .flatten()
            .map(|row| row.text)
            .collect();
        assert_eq!(
            texts,
            ["Noise 4 of 5", "Performance 2 of 5", "Battery 5 of 5"]
        );
    }

    #[test]
    fn unknown_and_max_have_no_rating_rows() {
        assert_eq!(rating_rows(&Ratings::UnknownLevel), None);
        assert_eq!(rating_rows(&Ratings::NotAvailableYet), None);
    }

    #[test]
    fn bars_fill_in_fifths() {
        let ratings = Ratings::Estimated(Scores::new(1, 3, 5).expect_scores());
        let percents: Vec<f32> = rating_rows(&ratings)
            .into_iter()
            .flatten()
            .map(|row| row.percent)
            .collect();
        assert_eq!(percents, [20., 60., 100.]);
    }

    #[test]
    fn samples_cover_estimated_unknown_and_max() {
        let modes = sample_modes();
        assert!(
            modes
                .iter()
                .any(|mode| matches!(mode.ratings, Ratings::Estimated(_)))
        );
        assert!(
            modes
                .iter()
                .any(|mode| mode.ratings == Ratings::UnknownLevel)
        );
        assert!(
            modes
                .iter()
                .any(|mode| mode.ratings == Ratings::NotAvailableYet)
        );
    }

    /// Tests may assume a valid score; code outside tests may not.
    trait ExpectScores {
        fn expect_scores(self) -> Scores;
    }

    impl ExpectScores for Option<Scores> {
        fn expect_scores(self) -> Scores {
            match self {
                Some(scores) => scores,
                None => unreachable!("test scores are in range"),
            }
        }
    }
}
