//! The point table: the curve as numbers, and the alternative to dragging.

use alien_core::CurvePoint;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, Focusable as _, Pixels, SharedString, Subscription, Window, div, px,
};

use super::Page;
use crate::components::explain::explain;
use crate::components::explanations::fans as texts;
use crate::theme::size::*;

const LABEL_WIDTH: Pixels = px(72.);
const COLUMN_WIDTH: Pixels = px(56.);
const INPUT_HEIGHT: Pixels = px(28.);

/// The two inputs of one point.
pub struct Column {
    pub(super) temperature: Entity<InputState>,
    pub(super) boost: Entity<InputState>,
    _subscriptions: [Subscription; 2],
}

#[derive(Clone, Copy)]
enum Field {
    Temperature,
    Boost,
}

impl Page {
    /// Makes the inputs match the selected curve.
    pub(super) fn sync_table(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let points = self
            .draft
            .curve()
            .map(|curve| curve.points().to_vec())
            .unwrap_or_default();
        self.columns.truncate(points.len());
        while self.columns.len() < points.len() {
            let column = self.column(self.columns.len(), window, cx);
            self.columns.push(column);
        }
        for (column, point) in self.columns.iter().zip(points) {
            set_text(&column.temperature, point.temperature, window, cx);
            set_text(&column.boost, point.boost, window, cx);
        }
    }

    /// Takes a number typed into the focused cell but not yet entered.
    pub(super) fn commit_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let focused = |input: &Entity<InputState>| input.focus_handle(cx).is_focused(window);
        let typed = self.columns.iter().enumerate().find_map(|(index, column)| {
            if focused(&column.temperature) {
                Some((index, Field::Temperature, column.temperature.clone()))
            } else if focused(&column.boost) {
                Some((index, Field::Boost, column.boost.clone()))
            } else {
                None
            }
        });
        if let Some((index, field, input)) = typed {
            self.read_cell(index, field, &input, window, cx);
        }
    }

    fn column(&self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> Column {
        let temperature = cx.new(|cx| InputState::new(window, cx));
        let boost = cx.new(|cx| InputState::new(window, cx));
        let mut listen = |input: &Entity<InputState>, field| {
            cx.subscribe_in(input, window, move |page, input, event, window, cx| {
                // Read on leaving or Enter, so a half-typed number stays.
                if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                    page.read_cell(index, field, input, window, cx);
                }
            })
        };
        let subscriptions = [
            listen(&temperature, Field::Temperature),
            listen(&boost, Field::Boost),
        ];
        Column {
            temperature,
            boost,
            _subscriptions: subscriptions,
        }
    }

    fn read_cell(
        &mut self,
        index: usize,
        field: Field,
        input: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let typed = input.read(cx).value();
        let current = self
            .draft
            .curve()
            .and_then(|curve| curve.points().get(index).copied());
        let Some(current) = current else {
            return;
        };
        let result = match typed.trim().parse::<i64>() {
            Ok(number) => {
                let number = u8::try_from(number.clamp(0, 100)).unwrap_or(100);
                let target = match field {
                    Field::Temperature => CurvePoint::new(number, current.boost),
                    Field::Boost => CurvePoint::new(current.temperature, number),
                };
                if target == current {
                    // Not an edit, so a drag that just started goes on.
                    self.notice = None;
                    self.sync_table(window, cx);
                    cx.notify();
                    return;
                }
                self.draft.move_to(index, target)
            }
            Err(_) => Err("Enter a whole number from 0 to 100."),
        };
        self.after_edit(result, window, cx);
    }

    pub(super) fn table(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let labels = div()
            .w(LABEL_WIDTH)
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(SPACE_1)
            .text_color(cx.theme().muted_foreground)
            .child(row("°C"))
            .child(row("%"));
        let columns: Vec<_> = (0..self.columns.len())
            .filter_map(|index| Some(self.table_column(index, self.columns.get(index)?, cx)))
            .collect();
        div()
            .id("point-table")
            .overflow_x_scroll()
            .track_scroll(&self.table_scroll)
            .flex()
            .gap(SPACE_1)
            .py(SPACE_2)
            .child(labels)
            .children(columns)
    }

    fn table_column(
        &self,
        index: usize,
        column: &Column,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let cell = |input: &Entity<InputState>, name: &str| {
            let label: SharedString = format!("Point {} {name}", index + 1).into();
            Input::new(input).small().aria_label(label)
        };
        // The first and last points stay at 0 °C and 100 °C.
        let endpoint = index == 0 || index + 1 == self.columns.len();
        let temperature = cell(&column.temperature, "temperature").disabled(endpoint);
        let selected = cx.theme().list_active;
        div()
            .w(COLUMN_WIDTH)
            .flex_shrink_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(SPACE_1)
            .when(index == self.draft.point, |column| column.bg(selected))
            .child(row(explain(
                ("explain-temperature", index),
                format!("Point {} temperature", index + 1),
                texts::POINT_TEMPERATURE,
                temperature,
            )))
            .child(row(explain(
                ("explain-boost", index),
                format!("Point {} boost", index + 1),
                texts::POINT_BOOST,
                cell(&column.boost, "boost"),
            )))
            .when(!endpoint, |element| {
                let remove = Button::new(("remove-point", index))
                    .ghost()
                    .small()
                    .icon(IconName::X)
                    .accessibility_label(format!("Remove point {}", index + 1))
                    .on_click(cx.listener(move |page, _, window, cx| {
                        let result = page.draft.remove(index);
                        page.after_edit(result, window, cx);
                    }));
                let label = format!("Remove point {}", index + 1);
                let id = ("explain-remove", index);
                element.child(explain(id, label, texts::REMOVE_POINT, remove))
            })
    }
}

/// Keeps the labels level with the inputs beside them.
fn row(content: impl IntoElement) -> impl IntoElement {
    div()
        .h(INPUT_HEIGHT)
        .w_full()
        .flex()
        .items_center()
        // An explanation around an input must not shrink it.
        .child(div().flex_1().min_w_0().child(content))
}

fn set_text(input: &Entity<InputState>, value: u8, window: &mut Window, cx: &mut Context<Page>) {
    input.update(cx, |input, cx| {
        if input.value().as_ref() != value.to_string() {
            input.set_value(value.to_string(), window, cx);
        }
    });
}
