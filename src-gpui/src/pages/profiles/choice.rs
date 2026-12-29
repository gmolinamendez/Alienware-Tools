//! The four cards as the profile stores them.

use alien_core::{CoolingChoice, FanSettings, PowerModes};

use crate::components::simple_choices::{BALANCED, QUIET, SimpleChoice};

/// The card a profile marks. `None` until the user has chosen.
pub(super) fn marked(fans: Option<&FanSettings>) -> Option<SimpleChoice> {
    Some(match fans?.cooling()? {
        CoolingChoice::Quiet => SimpleChoice::Quiet,
        CoolingChoice::Balanced => SimpleChoice::Balanced,
        CoolingChoice::Maximum => SimpleChoice::MaximumFans,
        CoolingChoice::Custom => SimpleChoice::Custom,
        CoolingChoice::FullGaming => return None,
    })
}

/// `fans` with `choice` picked. Quiet and Balanced also set the plugged-in
/// mode. Curves and the battery mode stay, so that Custom finds them again.
pub(super) fn chosen(fans: &FanSettings, choice: SimpleChoice) -> Option<FanSettings> {
    let old = fans.power_modes();
    let mode = |ac| {
        let battery = old.and_then(|modes| modes.battery);
        Some(PowerModes { ac, battery })
    };
    let (cooling, modes) = match choice {
        SimpleChoice::Quiet => (CoolingChoice::Quiet, mode(QUIET)),
        SimpleChoice::Balanced => (CoolingChoice::Balanced, mode(BALANCED)),
        // Until a profile can keep it.
        SimpleChoice::FullGaming => return None,
        SimpleChoice::MaximumFans => (CoolingChoice::Maximum, old),
        SimpleChoice::Custom => (CoolingChoice::Custom, old),
    };
    let fans = FanSettings::new(modes, fans.curves().to_vec()).ok()?;
    Some(fans.with_cooling(Some(cooling)))
}
