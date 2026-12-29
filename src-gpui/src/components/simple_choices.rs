//! The big choices: Quiet, Balanced, Full Gaming, Maximum fans and Custom. They show
//! which one is in force, or which one a profile keeps, and report presses.
//! Nothing here sends anything, so any page can use them.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, Pixels, SharedString, Window, div, px};

use crate::components::explain::explain;
use crate::components::explanations::choices as texts;
use crate::theme::size::*;

const CARD_WIDTH: Pixels = px(220.);
/// Room for the name and two lines of text. A reason or a note makes the card,
/// and on a stretched row its neighbours, higher.
const CARD_MIN_HEIGHT: Pixels = px(76.);
const NAME_SIZE: Pixels = px(18.);
/// How the hover of a choice that writes ends.
const CONFIRMS: &str = " You confirm first.";

/// The firmware's codes for the two named power modes.
pub const QUIET: u8 = 163;
pub const BALANCED: u8 = 160;

const NO_QUIET: &str = "This laptop has no Quiet mode.";
const NO_BALANCED: &str = "This laptop has no Balanced mode.";

/// Why the named mode `code` can never be used here, if every power state's
/// mode is known and none is it. `learned` holds those modes. `None` while
/// one is still unknown.
pub fn absent_mode(code: u8, learned: &[Option<u8>]) -> Option<&'static str> {
    let why = match code {
        QUIET => NO_QUIET,
        BALANCED => NO_BALANCED,
        _ => return None,
    };
    let all_known = !learned.is_empty() && learned.iter().all(Option::is_some);
    (all_known && !learned.contains(&Some(code))).then_some(why)
}

/// What the marked card means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marks {
    /// The choice in force on the computer.
    InForce,
    /// The choice a profile keeps. Nothing on the computer changes.
    Kept,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimpleChoice {
    Quiet,
    Balanced,
    FullGaming,
    MaximumFans,
    Custom,
}

impl SimpleChoice {
    pub const ALL: [Self; 5] = [
        Self::Quiet,
        Self::Balanced,
        Self::FullGaming,
        Self::MaximumFans,
        Self::Custom,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Quiet => "Quiet",
            Self::Balanced => "Balanced",
            Self::FullGaming => "Full Gaming",
            Self::MaximumFans => "Maximum fans",
            Self::Custom => "Custom",
        }
    }

    pub fn sentence(self) -> &'static str {
        match self {
            Self::Quiet => "Less noise. The computer may run warmer.",
            Self::Balanced => "Everyday use. The computer sets the fan speed.",
            Self::FullGaming => "Fastest and loudest. For games, plugged in.",
            Self::MaximumFans => "Every fan at 100 %. Not G-Mode. Same power limits.",
            Self::Custom => "Your own fan curve and all other settings.",
        }
    }

    /// A profile's Custom holds no curve editor, so it promises less.
    fn sentence_for(self, marks: Marks) -> &'static str {
        match (self, marks) {
            (Self::Custom, Marks::Kept) => "A power mode you pick, and fan curves.",
            _ => self.sentence(),
        }
    }

    /// Shown on hover and keyboard focus, where the choice is used at once.
    fn explanation(self) -> &'static str {
        match self {
            Self::Quiet => texts::QUIET,
            Self::Balanced => texts::BALANCED,
            Self::FullGaming => texts::FULL_GAMING,
            Self::MaximumFans => texts::MAXIMUM_FANS,
            Self::Custom => texts::CUSTOM,
        }
    }

    /// A locked card asks nothing, so its hover must not promise a question.
    fn hover_text(self, locked: bool) -> &'static str {
        let text = self.explanation();
        match text.strip_suffix(CONFIRMS) {
            Some(without) if locked => without,
            _ => text,
        }
    }

    fn icon(self) -> IconName {
        match self {
            Self::Quiet => IconName::Leaf,
            Self::Balanced => IconName::Scale,
            Self::FullGaming => IconName::Gamepad2,
            Self::MaximumFans => IconName::Fan,
            Self::Custom => IconName::SlidersHorizontal,
        }
    }
}

impl Marks {
    /// What a screen reader adds to the marked card.
    fn said(self) -> &'static str {
        match self {
            Self::InForce => "in use",
            Self::Kept => "kept in this profile",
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

/// What to show. `selected` is what [`Marks`] says it is, never just the card
/// last pressed.
#[derive(Clone, Copy, Debug)]
pub struct Shown {
    pub selected: Option<SimpleChoice>,
    /// Whether what "Custom" opens is on screen.
    pub custom_open: bool,
}

/// `custom_note` is a line of its own on the "Custom" card.
pub fn simple_choices(
    shown: Shown,
    blocked: impl Fn(SimpleChoice) -> Option<Blocked>,
    custom_note: Option<&'static str>,
    on_pick: impl Fn(SimpleChoice, &mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let cards = cards(Marks::InForce, shown, &blocked, custom_note, on_pick, cx);
    choice_row(cards.map(|(choice, card)| {
        let id = ("explain-choice", choice as usize);
        let text = choice.hover_text(blocked(choice).is_some());
        explain(id, choice.name(), text, card)
    }))
}

/// The cards, for a page that wraps each one before laying them out.
pub fn choice_cards(
    marks: Marks,
    shown: Shown,
    blocked: impl Fn(SimpleChoice) -> Option<Blocked>,
    on_pick: impl Fn(SimpleChoice, &mut Window, &mut App) + 'static,
    cx: &App,
) -> [(SimpleChoice, Button); 5] {
    cards(marks, shown, blocked, None, on_pick, cx)
}

fn cards(
    marks: Marks,
    shown: Shown,
    blocked: impl Fn(SimpleChoice) -> Option<Blocked>,
    custom_note: Option<&'static str>,
    on_pick: impl Fn(SimpleChoice, &mut Window, &mut App) + 'static,
    cx: &App,
) -> [(SimpleChoice, Button); 5] {
    let on_pick = Rc::new(on_pick);
    SimpleChoice::ALL.map(|choice| {
        let why = blocked(choice);
        let on_pick = on_pick.clone();
        let note = custom_note.filter(|_| choice == SimpleChoice::Custom);
        let card = card(choice, marks, shown, why, note, cx)
            .on_click(move |_, window, cx| on_pick(choice, window, cx));
        (choice, card)
    })
}

/// Cards side by side, wrapping where there is no room.
pub fn choice_row<E: IntoElement>(cards: impl IntoIterator<Item = E>) -> Div {
    let slots = cards
        .into_iter()
        // One column each, so that a card fills the height of its row.
        .map(|card| {
            div()
                .grid()
                .grid_cols(1)
                .w(CARD_WIDTH)
                .flex_grow(1.)
                .child(card)
        });
    div().flex().flex_wrap().gap(SPACE_3).children(slots)
}

/// A blocked card stays in the tab order, so that its reason can be reached.
/// The one in force is never greyed, also when it cannot be pressed.
fn card(
    choice: SimpleChoice,
    marks: Marks,
    shown: Shown,
    why: Option<Blocked>,
    note: Option<&'static str>,
    cx: &App,
) -> Button {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let chosen = shown.selected == Some(choice);
    let open = choice == SimpleChoice::Custom && shown.custom_open;
    let sentence = if open {
        "Shown below. Press again to close."
    } else {
        choice.sentence_for(marks)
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
        chosen.then(|| marks.said().to_owned()),
        reason.as_ref().map(ToString::to_string),
        note.map(str::to_owned),
    ];
    let small = |text: SharedString| div().text_size(TYPE_LABEL).child(text);
    let content = div()
        .size_full()
        .flex()
        .flex_col()
        .justify_start()
        .gap(SPACE_1)
        .whitespace_normal()
        .child(name)
        .child(small(sentence.into()).text_color(muted))
        .children(reason.map(|why| small(why).debug_selector(|| "card-reason".into())))
        .children(note.map(|note| small(note.into()).debug_selector(|| "card-note".into())));
    Button::new(choice.name())
        .w_full()
        // Not the button's own fixed height.
        .h_auto()
        .min_h(CARD_MIN_HEIGHT)
        .px(SPACE_3)
        .py(SPACE_2)
        .debug_selector(move || format!("choice-card-{}", choice as usize))
        .border_1()
        .border_color(theme.input)
        .when(chosen, |card| card.border_2().border_color(theme.primary))
        .accessibility_label(spoken.into_iter().flatten().collect::<Vec<_>>().join(", "))
        .child(content)
}

#[cfg(test)]
mod tests {
    use gpui_kit::{Context, TestAppContext, size};

    use super::*;

    const LONG_REASON: &str = "Full Gaming is off on battery. Plug the computer in, then try \
                               again. The other choices work as before.";

    /// The five cards in one row, one of them with a reason.
    struct Row;

    impl Render for Row {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let shown = Shown {
                selected: None,
                custom_open: false,
            };
            let blocked = |choice| {
                (choice == SimpleChoice::FullGaming).then(|| Blocked::Because(LONG_REASON.into()))
            };
            simple_choices(shown, blocked, None, |_, _, _| {}, cx)
        }
    }

    #[gpui_kit::test]
    fn a_reason_makes_the_whole_row_higher_and_stays_inside_its_card(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(cx);
        });
        let (_, cx) = cx.add_window_view(|_, _| Row);
        cx.simulate_resize(size(px(1280.), px(720.)));
        cx.run_until_parked();

        let cards: Vec<_> = [
            "choice-card-0",
            "choice-card-1",
            "choice-card-2",
            "choice-card-3",
            "choice-card-4",
        ]
        .into_iter()
        .filter_map(|card| cx.debug_bounds(card))
        .collect();
        assert_eq!(cards.len(), 5);
        let height = cards[2].size.height;
        assert!(height > CARD_MIN_HEIGHT, "{height:?}");
        assert!(
            cards.iter().all(|card| card.size.height == height),
            "{cards:?}"
        );
        let reason = cx.debug_bounds("card-reason");
        assert!(
            reason.is_some_and(|reason| reason.bottom() <= cards[2].bottom()),
            "{reason:?} {cards:?}"
        );
    }

    #[test]
    fn a_mode_is_absent_only_when_every_mode_is_known_without_it() {
        let balanced_only = [Some(BALANCED), Some(161)];

        assert_eq!(absent_mode(QUIET, &balanced_only), Some(NO_QUIET));
        assert_eq!(absent_mode(BALANCED, &balanced_only), None);
        assert_eq!(absent_mode(BALANCED, &[Some(QUIET)]), Some(NO_BALANCED));
        // One still to be used, or nothing read yet: it may be the one.
        assert_eq!(absent_mode(QUIET, &[Some(BALANCED), None]), None);
        assert_eq!(absent_mode(QUIET, &[]), None);
    }

    #[test]
    fn a_locked_card_does_not_promise_a_question() {
        for choice in [
            SimpleChoice::Quiet,
            SimpleChoice::Balanced,
            SimpleChoice::FullGaming,
            SimpleChoice::MaximumFans,
        ] {
            assert!(choice.hover_text(false).ends_with("You confirm first."));
            assert!(!choice.hover_text(true).contains("confirm"));
        }
    }
}
