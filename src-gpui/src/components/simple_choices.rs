//! The four big choices: Quiet, Balanced, Maximum fans and Custom. It shows
//! which one is in force and reports presses. It sends nothing, so any page
//! can use it.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::prelude::*;
use gpui_kit::{App, Pixels, SharedString, Window, div, px};

use crate::theme::size::*;

const CARD_WIDTH: Pixels = px(220.);
/// Room for the name, two lines of text and three of a reason.
const CARD_HEIGHT: Pixels = px(132.);
const NAME_SIZE: Pixels = px(18.);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimpleChoice {
    Quiet,
    Balanced,
    MaximumFans,
    Custom,
}

impl SimpleChoice {
    pub const ALL: [Self; 4] = [Self::Quiet, Self::Balanced, Self::MaximumFans, Self::Custom];

    pub fn name(self) -> &'static str {
        match self {
            Self::Quiet => "Quiet",
            Self::Balanced => "Balanced",
            Self::MaximumFans => "Maximum fans",
            Self::Custom => "Custom",
        }
    }

    pub fn sentence(self) -> &'static str {
        match self {
            Self::Quiet => "Less noise. The computer may run warmer.",
            Self::Balanced => "Everyday use. The computer sets the fan speed.",
            Self::MaximumFans => "Every fan at 100 %. Not G-Mode. Same power limits.",
            Self::Custom => "Your own fan curve and all other settings.",
        }
    }

    fn icon(self) -> IconName {
        match self {
            Self::Quiet => IconName::Leaf,
            Self::Balanced => IconName::Scale,
            Self::MaximumFans => IconName::Fan,
            Self::Custom => IconName::SlidersHorizontal,
        }
    }
}

/// Why a choice cannot be used now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Blocked {
    /// Written inside its card.
    Because(SharedString),
    /// The page says it once, outside the cards.
    SaidElsewhere,
}

/// What to show. `selected` is the choice in force on the computer, not the
/// one last pressed.
#[derive(Clone, Copy, Debug)]
pub struct Shown {
    pub selected: Option<SimpleChoice>,
    /// Whether what "Custom" opens is on screen.
    pub custom_open: bool,
}

pub fn simple_choices(
    shown: Shown,
    blocked: impl Fn(SimpleChoice) -> Option<Blocked>,
    on_pick: impl Fn(SimpleChoice, &mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let on_pick = Rc::new(on_pick);
    let cards = SimpleChoice::ALL.map(|choice| {
        let why = blocked(choice);
        let on_pick = on_pick.clone();
        card(choice, shown, why, cx).on_click(move |_, window, cx| on_pick(choice, window, cx))
    });
    let slots = cards.map(|card| div().w(CARD_WIDTH).flex_grow(1.).child(card));
    div().flex().flex_wrap().gap(SPACE_3).children(slots)
}

/// A blocked card stays in the tab order, so that its reason can be reached.
/// The one in force is never greyed, also when it cannot be pressed.
fn card(choice: SimpleChoice, shown: Shown, why: Option<Blocked>, cx: &App) -> Button {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let chosen = shown.selected == Some(choice);
    let open = choice == SimpleChoice::Custom && shown.custom_open;
    let sentence = if open {
        "Shown below. Press again to close."
    } else {
        choice.sentence()
    };
    let name = div()
        .flex()
        .items_center()
        .gap(SPACE_2)
        .text_size(NAME_SIZE)
        .when(why.is_some() && !chosen, |name| name.text_color(muted))
        .child(Icon::new(choice.icon()).size(NAME_SIZE))
        .child(div().flex_1().child(choice.name()))
        .when(chosen, |name| name.child(Icon::new(IconName::Check)))
        .when(open, |name| name.child(Icon::new(IconName::ChevronUp)));
    let reason = match &why {
        Some(Blocked::Because(reason)) => Some(reason.clone()),
        _ => None,
    };
    let spoken = [
        Some(choice.name().to_owned()),
        chosen.then(|| "in use".to_owned()),
        reason.as_ref().map(ToString::to_string),
    ];
    let small = |text: SharedString| div().text_size(TYPE_LABEL).child(text);
    let content = div()
        .size_full()
        .flex()
        .flex_col()
        .justify_start()
        .gap(SPACE_2)
        .whitespace_normal()
        .child(name)
        .child(small(sentence.into()).text_color(muted))
        .children(reason.map(small));
    Button::new(choice.name())
        .w_full()
        .h(CARD_HEIGHT)
        .p(SPACE_3)
        .border_1()
        .border_color(theme.input)
        .when(chosen, |card| card.border_2().border_color(theme.primary))
        .accessibility_label(spoken.into_iter().flatten().collect::<Vec<_>>().join(", "))
        .child(content)
}
