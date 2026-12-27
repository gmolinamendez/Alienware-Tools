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
