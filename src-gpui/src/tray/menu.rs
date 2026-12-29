//! What the icon's menu and hover text say. Plain data, so that it is tested
//! without Windows.

use alien_core::TemperatureReading;

use crate::components::simple_choices::SimpleChoice;

const APP: &str = "Alienware Tools";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Command {
    Open,
    Choose(SimpleChoice),
    TurnControlOff,
    Exit,
}

impl Command {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Open => "Open Alienware Tools",
            Self::Choose(choice) => choice.name(),
            Self::TurnControlOff => "Turn control off",
            Self::Exit => "Exit",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Entry {
    Item {
        command: Command,
        /// The choice that is really on.
        marked: bool,
        greyed: bool,
    },
    Separator,
}

/// What the menu is made from, read from the service.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct State {
    pub(super) in_force: Option<SimpleChoice>,
    /// The choices the window would not take now, in [`SimpleChoice::ALL`]
    /// order.
    pub(super) locked: [bool; SimpleChoice::ALL.len()],
    pub(super) control_on: bool,
    /// Degrees Celsius, only from a reading that is not old.
    pub(super) hottest: Option<f32>,
}

pub(super) fn entries(state: State) -> Vec<Entry> {
    let item = |command| Entry::Item {
        command,
        marked: false,
        greyed: false,
    };
    let choices = SimpleChoice::ALL.into_iter().zip(state.locked);
    let choices = choices.map(|(choice, locked)| Entry::Item {
        command: Command::Choose(choice),
        marked: state.in_force == Some(choice),
        greyed: locked,
    });
    let mut entries = vec![item(Command::Open), Entry::Separator];
    entries.extend(choices);
    entries.push(Entry::Separator);
    if state.control_on {
        entries.push(item(Command::TurnControlOff));
    }
    entries.push(item(Command::Exit));
    entries
}

/// The highest temperature that may be shown.
pub(super) fn hottest(temperatures: &[TemperatureReading]) -> Option<f32> {
    let degrees = temperatures
        .iter()
        .filter_map(TemperatureReading::shown_degrees);
    degrees.reduce(f32::max)
}

pub(super) fn hover_text(state: State) -> String {
    let choice = state.in_force.map(|choice| choice.name().to_owned());
    let hottest = state
        .hottest
        .map(|degrees| format!("Hottest {degrees:.0} °C"));
    let known: Vec<String> = [choice, hottest].into_iter().flatten().collect();
    if known.is_empty() {
        APP.to_owned()
    } else {
        format!("{APP}\n{}", known.join(" · "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alien_core::Celsius;

    fn labels(state: State) -> Vec<&'static str> {
        entries(state)
            .into_iter()
            .filter_map(|entry| match entry {
                Entry::Item { command, .. } => Some(command.label()),
                Entry::Separator => None,
            })
            .collect()
    }

    #[test]
    fn turning_control_off_is_offered_only_while_it_is_on() {
        let off = labels(State::default());
        let on = labels(State {
            control_on: true,
            ..State::default()
        });

        assert!(!off.contains(&"Turn control off"));
        assert!(on.contains(&"Turn control off"));
        assert_eq!(off.first(), Some(&"Open Alienware Tools"));
        assert_eq!(on.last(), Some(&"Exit"));
    }

    #[test]
    fn only_the_choice_in_force_is_marked_and_locked_ones_are_greyed() {
        let state = State {
            in_force: Some(SimpleChoice::Balanced),
            locked: [true, false, false, true, false],
            ..State::default()
        };
        let flags: Vec<(bool, bool)> = entries(state)
            .into_iter()
            .filter_map(|entry| match entry {
                Entry::Item {
                    command: Command::Choose(_),
                    marked,
                    greyed,
                } => Some((marked, greyed)),
                _ => None,
            })
            .collect();

        assert_eq!(
            flags,
            [
                (false, true),
                (true, false),
                (false, false),
                (false, true),
                (false, false)
            ]
        );
    }

    #[test]
    fn the_hover_text_says_only_what_is_known() {
        let both = State {
            in_force: Some(SimpleChoice::Quiet),
            hottest: Some(54.4),
            ..State::default()
        };

        assert_eq!(hover_text(State::default()), "Alienware Tools");
        assert_eq!(hover_text(both), "Alienware Tools\nQuiet · Hottest 54 °C");
    }

    #[test]
    fn a_nonsense_reading_is_never_the_hottest() {
        let reading = |degrees| TemperatureReading {
            name: "SSD".to_owned(),
            temperature: Celsius::new(degrees).ok(),
        };

        assert_eq!(hottest(&[reading(54.0), reading(130.0)]), Some(54.0));
        assert_eq!(hottest(&[reading(130.0)]), None);
    }
}
