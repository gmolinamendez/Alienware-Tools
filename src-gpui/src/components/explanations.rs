//! Every explanation shown on hover and keyboard focus, so the wording is in
//! one place. One or two short sentences in plain words: what the control does
//! and what changes for the user. Nothing here goes beyond the design
//! documents; what is not measured says "estimated".
//!
//! Settings has none: each row there already has a text under it.

use alien_core::PowerMode;

pub mod overview {
    pub const SENSOR_LIST: &str = "Shows or hides the temperature of every sensor, hottest first.";
    /// One text for all three tiles: the sensor in a place is not always the
    /// processor or graphics card.
    pub const TEMPERATURE: &str =
        "The temperature of the sensor named here. A rising line means it is heating up.";
    /// The names the tool gives to sensors it cannot place.
    const UNPLACED: &str = "ESIF sensor";

    /// The explanation of the tile of the sensor called `name`.
    pub fn temperature(name: &str) -> &'static str {
        if name.starts_with(UNPLACED) {
            "A temperature sensor inside the computer. The PC does not say where."
        } else {
            TEMPERATURE
        }
    }

    pub const FASTEST_FAN: &str =
        "The speed of the fastest fan, in turns per minute. Faster fans are usually louder.";
    pub const TEMPERATURE_HISTORY: &str =
        "Recent temperatures of each sensor. Use it to see if heat is rising or falling.";
    pub const G_MODE: &str =
        "The computer's maximum setting: fans at full speed and faster performance. It is loud.";
    pub const FAN: &str = "How fast this fan spins. The BIOS lists a lower speed than these \
                           fans can reach, so full speed can read above it. The app never asks \
                           for more than 100 % fan power.";
    pub const LIGHT_DEVICES: &str =
        "How many lighting devices the app found. One device can hold many lights.";
    pub const OPEN_FANS: &str = "Goes to the Fans page. Nothing on the computer changes.";
    pub const OPEN_LIGHTING: &str = "Goes to the Lighting page. The lights do not change.";
    pub const DETECT_LIGHTS: &str = "Looks for lighting devices again.";
    pub const RETRY: &str = "Reads this information again. Nothing on the computer changes.";
}

pub mod rating {
    pub const NOISE: &str = "Estimated fan noise, from 1 to 5. 5 is the loudest.";
    pub const PERFORMANCE: &str = "Estimated speed, from 1 to 5. 5 is the fastest.";
    pub const HEAT: &str = "Estimated heat, from 1 to 5. 5 is the hottest.";
}

/// The explanation of a power mode card, by raw firmware ID.
pub fn power_mode(raw: u8) -> &'static str {
    match raw {
        PowerMode::MANUAL_RAW => {
            "Your fan curve decides noise and temperature. The computer still sets the performance limits."
        }
        160 => "Estimated: medium noise, speed and heat. A middle choice for everyday use.",
        161 => "Estimated: faster and warmer than Balanced, with similar fan noise.",
        162 => "Estimated: quieter and cooler than Balanced, and slower.",
        163 => "Estimated: the least fan noise. Heavy tasks take longer than in Balanced.",
        164 => "Estimated: faster than Balanced, with louder fans and more heat.",
        165 => "Estimated: the slowest choice, with the least heat and very little noise.",
        PowerMode::G_MODE_RAW => {
            "Fans run at full speed for faster performance, so it is very loud. Heat is estimated."
        }
        _ => "The app has no information on how loud, fast or hot this level is.",
    }
}

/// For the four big choices: more than the sentence on each card says. They
/// are read on the Fans page and on Overview.
pub mod choices {
    pub const QUIET: &str =
        "Asks the computer to keep fan noise low. Heavy work can take longer. You confirm first.";
    pub const BALANCED: &str =
        "The everyday setting: the computer decides how fast the fans spin. You confirm first.";
    pub const FULL_GAMING: &str = "Turns G-Mode on, runs the fans at the highest speed and sets \
                                   the CPU boost to Aggressive. Choosing another button puts the \
                                   old CPU setting back. You confirm first.";
    pub const MAXIMUM_FANS: &str = "Holds every fan at full speed until you pick something else \
                                    or turn control off. Loud. You confirm first.";
    pub const CUSTOM: &str = "Goes to the detailed settings. That alone changes nothing.";
    pub const SET_UP_MODES: &str =
        "Goes to the list of power modes on the Fans tab. That alone changes nothing.";
}

/// For the Fans page, design section 4.2.
pub mod fans {
    pub const POWER_MODE_LIST: &str =
        "Picks how the computer balances speed, heat and fan noise. Apply it to take effect.";
    pub const POWER_MODE_ON_BATTERY: &str = "The power mode used while running on battery.";
    pub const G_MODE: &str = super::overview::G_MODE;
    pub const RENAME_POWER_MODE: &str =
        "Gives this power mode your own name. Only the name changes.";
    pub const FAN_LIST: &str = "Picks which fan you are editing.";
    pub const SENSOR_LIST: &str =
        "Shows every temperature sensor, or only those that drive this fan.";
    pub const SENSOR_DRIVES_FAN: &str =
        "Lets this temperature control the fan. With several, the highest boost wins.";
    pub const RENAME_SENSOR: &str =
        "Gives this sensor your own name. An empty name brings back the original one.";
    pub const RESET_MAXIMUMS: &str = "Starts the highest temperature readings again from now.";
    pub const CURVE: &str = "Sets how much fans are boosted at each temperature. More boost means \
                             more cooling and more noise.";
    pub const POINT_TEMPERATURE: &str = "The temperature of this point on the curve.";
    pub const POINT_BOOST: &str =
        "The fan boost at this temperature. Higher usually means louder and cooler.";
    pub const ADD_POINT: &str = "Adds a point to the curve.";
    pub const REMOVE_POINT: &str = "Removes this point from the curve.";
    pub const APPLY_MODE: &str = "Uses the power mode you picked, after you confirm.";
    pub const EDIT_CURVE: &str = "Shows this sensor's curve, so that you can change it.";
    pub const COPY_TO_ALL: &str = "Gives every other fan the same sensors and curves as this one.";
    pub const UNDO: &str = "Takes back your last change to the curve.";
    pub const REDO: &str = "Puts back the change you took back.";
    pub const REVERT: &str =
        "Puts this curve back to how it was when you opened the app. You are asked first.";
    pub const APPLY_CURVE: &str =
        "Sends the curve to the computer after you confirm. Fan noise and temperature can change.";
    pub const CLEAR_CURVES: &str = "Removes every curve of this fan after you confirm.";
    pub const CALIBRATE: &str = "Measures the highest boost of this fan. It takes minutes and the \
                                 fan speed changes while it runs.";
    pub const RESTORE_BOOST: &str = "Sets this fan's maximum boost back to 100.";
    pub const CPU_BOOST: &str = "A Windows setting for short bursts of processor speed. It can add \
                                 heat and fan noise.";
    pub const TEMPERATURE_LIMIT: &str =
        "The hottest the processor may get before it slows down. You confirm before it changes.";
    pub const MEMORY_PROFILE: &str =
        "Picks a memory speed profile (XMP). You confirm before it changes.";
}

/// For the Lighting page, design section 4.3.
pub mod lighting {
    pub const COLOUR_MODE: &str = "Sets colours and built-in effects for the lights.";
    pub const EVENTS_MODE: &str = "Changes light colours with what the computer is doing.";
    pub const AMBIENT_MODE: &str = "Makes the lights follow the colours on your screen.";
    pub const HAPTICS_MODE: &str = "Makes the lights react to sound.";
    pub const GRID_MODE: &str = "Runs moving effects across the lights.";
    pub const DEVICES: &str = "Shows the lighting devices and where each light is.";
    pub const REFRESH: &str = "Reads the lighting devices again. The lights do not change.";
    pub const ZONES: &str = "A zone is a group of lights that are set together.";
    pub const ADD_ZONE: &str = "Creates a new group of lights.";
    pub const REMOVE_ZONE: &str = "Deletes this group of lights.";
    pub const RENAME_ZONE: &str = "Gives this group your own name.";
    pub const LIGHT_GRID: &str = "Drag over the squares to choose which lights belong to the zone.";
    pub const GAUGE: &str = "Fills the lights like a meter, in the direction you pick.";
    pub const REVERSE: &str = "Fills the meter from the other end.";
    pub const GRADIENT: &str = "Blends the colours from one light to the next.";
    pub const EFFECT: &str = "Picks how the lights change, for example pulse or rainbow.";
    pub const COLOUR: &str = "Picks the colour of this step.";
    pub const FOLLOW_ACCENT: &str = "Uses the Windows accent colour.";
    pub const SPEED: &str = "Sets how fast the effect moves.";
    pub const LENGTH: &str = "Sets the length of each step of the effect.";
    pub const APPLY_TO_ZONE: &str = "Uses these settings on every light in the zone.";
    pub const DETECT: &str = super::overview::DETECT_LIGHTS;
    pub const RETRY: &str = super::overview::RETRY;
    pub const ZONE_COLOUR: &str = "Picks the colour for the selected zone. With several effect \
                                   steps, it changes the one shown.";
    pub const EFFECTS_TOGGLE: &str = "Shows or hides the effect steps of this zone.";
    pub const STEP: &str = "Picks which step of the effect you are editing.";
    pub const ADD_STEP: &str = "Adds a copy of this step after it.";
    pub const REMOVE_STEP: &str = "Removes the step shown.";
    pub const POWER_PLUGGED_IN: &str =
        "Picks the power button colour for when the computer is plugged in.";
    pub const POWER_ON_BATTERY: &str = "Picks the power button colour for battery power.";
    pub const APPLY_TO_POWER: &str = "Sets these two colours on the power button.";
    pub const POWER_SECTION: &str =
        "The colours the power button keeps. Nothing changes until you confirm.";
    pub const PICK_POWER_COLOUR: &str = "Picks this colour. Nothing is sent until you confirm.";
    pub const SAVE_POWER: &str = "Saves both colours in the laptop. You are asked first.";
    pub const PICK_COLOUR: &str = "Picks this colour. The lights change when you press the button.";
    pub const OWN_COLOUR: &str = "Picks any other colour.";
    pub const BRIGHTNESS: &str = "How bright the lights are. At 0 they are off.";
    pub const CHANGE_LIGHTS: &str = "Sends the colour to the lights. You are asked first.";
    pub const POWER_LIGHT_UNSET: &str = "The power button light.";
    pub const POWER_LIGHT: &str =
        "The power button light. Its colours are picked separately, under Power button.";
}

/// For the Profiles page, design sections 1.3 and 4.4.
pub mod profiles {
    pub const LIST: &str = "A profile is a saved set of choices you can switch between.";
    pub const ADD: &str = "Makes a copy of the selected profile.";
    pub const REMOVE: &str = "Deletes this profile. The default and the last one stay.";
    pub const RENAME: &str = "Gives this profile your own name.";
    pub const DEFAULT: &str = "Makes this the default profile.";
    pub const PRIORITY: &str = "Marks this as the priority profile.";
    pub const DIM_LIGHTS: &str = "Makes the lights darker while this profile is used.";
    pub const SOFTWARE_EFFECTS: &str = "Allows effects run by the app while this profile is used.";
    pub const KEEP_CHOICE: &str =
        "Keeps this choice in the profile. The computer does not change now.";
    pub const REFRESH_RATE: &str = "The screen refresh rate used with this profile.";
    pub const TRIGGERS: &str =
        "Chooses when this profile turns on, for example on battery or with an app.";
    pub const APPLICATIONS: &str = "Turns this profile on for these apps or folders.";
    pub const COPY_FROM_ACTIVE: &str =
        "Replaces part of this profile with the active one, after you confirm.";
    pub const DEVICE_EFFECTS: &str = "Effects the keyboard runs on its own with this profile.";
    pub const PROFILE: &str = "Shows what this profile holds. It does not use the profile.";
    pub const NAME: &str = "The name of this profile. Press Enter or leave the field to rename it.";
    pub const USE_PROFILE: &str =
        "Writes this profile's power mode and cooling to the computer. You are asked first.";
    pub const SET_UP_MODES: &str =
        "Goes to the list of power modes on the Fans page. Nothing changes until you pick one.";
    pub const USE_FANS_CURVES: &str = "Deletes the curves this profile keeps. You are asked first.";
    pub const PLUGGED_IN: &str =
        "The power mode this profile keeps for when the computer is plugged in.";
    pub const RESET_LIGHTS: &str =
        "Removes the light colours this profile keeps. You are asked first.";
    pub const SAVE: &str = "Writes your changes to the settings file, so they are there next time.";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sensor_the_computer_cannot_place_says_so() {
        let unplaced = overview::temperature("ESIF sensor 0");
        assert!(unplaced.ends_with("The PC does not say where."));
        assert_eq!(overview::temperature("RTX 4090"), overview::TEMPERATURE);
    }

    #[test]
    fn a_mode_nobody_has_rated_says_so() {
        let unknown = power_mode(200);
        assert!(unknown.contains("no information"));
        for raw in [160, 161, 162, 163, 164, 165] {
            assert!(power_mode(raw).starts_with("Estimated:"), "{raw}");
        }
    }
}
