//! The four big choices: Quiet, Balanced, Maximum fans and Custom. It shows
//! which one is in force and reports presses. It sends nothing, so any page
//! can use it.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Selectable as _};
use gpui_kit::prelude::*;
use gpui_kit::{App, Pixels, SharedString, Window, div, px};

use crate::theme::size::*;

const CARD_WIDTH: Pixels = px(220.);
const CARD_HEIGHT: Pixels = px(96.);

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
            Self::Custom => "Your own fan curve, and everything else.",
        }
    }
}

/// `selected` is the choice in force on the computer, not the one last
/// pressed. `blocked` says why a choice cannot be used; the reason is written
/// under it.
pub fn simple_choices(
    selected: Option<SimpleChoice>,
    blocked: impl Fn(SimpleChoice) -> Option<SharedString>,
    on_pick: impl Fn(SimpleChoice, &mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let on_pick = Rc::new(on_pick);
    let muted = cx.theme().muted_foreground;
    let cards = SimpleChoice::ALL.map(|choice| {
        let chosen = selected == Some(choice);
        let why = blocked(choice);
        let on_pick = on_pick.clone();
        let title = div()
            .flex()
            .items_center()
            .gap(SPACE_2)
            .when(chosen, |title| title.child(Icon::new(IconName::Check)))
            .child(choice.name());
        let text = div()
            .w_full()
            .flex()
            .flex_col()
            .items_start()
            .gap(SPACE_1)
            .whitespace_normal()
            .child(title)
            .child(
                div()
                    .text_size(TYPE_LABEL)
                    .text_color(muted)
                    .child(choice.sentence()),
            );
        let card = Button::new(choice.name())
            .w_full()
            .h(CARD_HEIGHT)
            .border_1()
            .border_color(if chosen {
                cx.theme().primary
            } else {
                cx.theme().input
            })
            .when(chosen, |card| card.border_2())
            .selected(chosen)
            .disabled(why.is_some())
            .accessibility_label(if chosen {
                format!("{}, in use", choice.name())
            } else {
                choice.name().to_owned()
            })
            .child(text)
            .on_click(move |_, window, cx| on_pick(choice, window, cx));
        div()
            .w(CARD_WIDTH)
            .flex_grow(1.)
            .flex()
            .flex_col()
            .gap(SPACE_1)
            .child(card)
            .children(why.map(|why| div().text_size(TYPE_LABEL).text_color(muted).child(why)))
    });
    div().flex().flex_wrap().gap(SPACE_3).children(cards)
}
