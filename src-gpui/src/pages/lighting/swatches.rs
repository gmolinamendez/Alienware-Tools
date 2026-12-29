//! A row of colour buttons and the "Own colour" picker.

use alien_core::Rgb;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::color_picker::{ColorPicker, ColorPickerState};
use gpui_kit::component::{ActiveTheme as _, Icon, Selectable as _, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Div, ElementId, Entity, SharedString, div};

use super::Page;
use super::controls::to_hsla;
use crate::components::explain::explain;
use crate::components::explanations::lighting as texts;
use crate::theme::size::*;

pub(super) const COLOURS: [(&str, Rgb); 6] = [
    ("White", rgb(255, 255, 255)),
    ("Red", rgb(255, 0, 0)),
    ("Orange", rgb(255, 128, 0)),
    ("Green", rgb(0, 255, 0)),
    ("Blue", rgb(0, 0, 255)),
    ("Purple", rgb(160, 0, 255)),
];

const fn rgb(red: u8, green: u8, blue: u8) -> Rgb {
    Rgb { red, green, blue }
}

/// The name and the numbers, for a question that must be exact.
pub(super) fn exact(colour: Rgb) -> String {
    let named = COLOURS.iter().find(|&&(_, known)| known == colour);
    let name = named.map_or("Own colour", |&(name, _)| name);
    let Rgb { red, green, blue } = colour;
    format!("{name} ({red}, {green}, {blue})")
}

/// One row of colours. `key` keeps the ids of rows apart, and `said` names the
/// row to a screen reader where there is more than one.
pub(super) struct Row<'a> {
    pub(super) key: &'static str,
    pub(super) said: Option<&'static str>,
    pub(super) chosen: Option<Rgb>,
    pub(super) own: &'a Entity<ColorPickerState>,
    /// What a press on a colour does, for its hover.
    pub(super) explanation: &'static str,
}

impl Row<'_> {
    pub(super) fn show(
        self,
        on_pick: impl Fn(&mut Page, Rgb, &mut Context<Page>) + Clone + 'static,
        cx: &mut Context<Page>,
    ) -> Div {
        let key = self.key;
        let buttons: Vec<_> = COLOURS
            .iter()
            .enumerate()
            .map(|(index, &(name, colour))| {
                let chosen = self.chosen == Some(colour);
                let said = match self.said {
                    Some(row) => SharedString::from(format!("{row}: {name}")),
                    None => name.into(),
                };
                let on_pick = on_pick.clone();
                let button = colour_button(key, index, (name, colour), chosen, cx)
                    .accessibility_label(said.clone())
                    .on_click(cx.listener(move |page, _, _, cx| on_pick(page, colour, cx)));
                let id = ElementId::from((
                    ElementId::Name(format!("explain-{key}").into()),
                    index.to_string(),
                ));
                explain(id, said, self.explanation, button)
            })
            .collect();
        let own = ColorPicker::new(self.own).label("Own colour");
        let id = ElementId::Name(format!("explain-own-{key}").into());
        // Above, where it does not cover the open picker.
        let own = explain(id, "Own colour", texts::OWN_COLOUR, own).above();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(SPACE_2)
            .children(buttons)
            .child(own)
    }
}

/// A square of the colour and its name. The chosen one has a tick and a thicker
/// edge, so that colour is not the only sign.
fn colour_button(
    key: &'static str,
    index: usize,
    (name, colour): (&'static str, Rgb),
    chosen: bool,
    cx: &App,
) -> Button {
    let theme = cx.theme();
    let square = div()
        .size(SPACE_4)
        .flex_shrink_0()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.input)
        .bg(to_hsla(colour));
    let content = div()
        .flex()
        .items_center()
        .gap(SPACE_2)
        .child(square)
        .child(name)
        .when(chosen, |content| {
            let tick = div()
                .debug_selector(move || format!("{key}-chosen-{index}"))
                .child(Icon::new(IconName::Check));
            content.child(tick)
        });
    Button::new((key, index))
        .large()
        .h(CONTROL_HEIGHT)
        .px(SPACE_3)
        .border_1()
        .border_color(theme.input)
        .when(chosen, |button| {
            button.border_2().border_color(theme.primary)
        })
        .selected(chosen)
        .debug_selector(move || format!("{key}-{index}"))
        .child(content)
}
