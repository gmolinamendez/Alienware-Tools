//! The one way a control explains itself: a short text on hover and on keyboard
//! focus, which a screen reader gets as the description of the control.
//!
//! The text sits below the control, or above it when asked or when there is no
//! room, so it never covers the control. The library tooltip follows the
//! pointer, so this component places the tooltip view itself.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, ElementExt as _};
use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, App, Bounds, Context, Deferred, ElementId, Entity, Pixels, Role,
    SharedString, Window, anchored, deferred, div,
};

use crate::theme::size::*;

/// Rest of the pointer before the text shows, so that crossing the page does
/// not flash texts.
pub const HOVER_DELAY: Duration = Duration::from_millis(400);

/// Where a control was last painted, shared between the control and the
/// explanation that must stay clear of it.
pub type Area = Rc<Cell<Bounds<Pixels>>>;

#[derive(Default)]
struct State {
    hovered: bool,
    rested: bool,
    dismissed: bool,
    /// Counts pointer entries and exits, so an old timer does nothing.
    visit: u64,
}

impl State {
    fn hover(&mut self, hovered: bool, cx: &mut Context<Self>) {
        self.visit += 1;
        self.hovered = hovered;
        self.rested = false;
        self.dismissed = false;
        cx.notify();
        if !hovered {
            return;
        }
        let visit = self.visit;
        cx.spawn(async move |state, cx| {
            cx.background_executor().timer(HOVER_DELAY).await;
            // An error means the control is gone, and so is its explanation.
            let _ = state.update(cx, |state, cx| {
                if state.visit == visit {
                    state.rested = true;
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

/// After a key press only the focused control explains itself; after pointer
/// input only the hovered one. So one text shows at a time.
fn visible(keyboard: bool, focused: bool, rested: bool, dismissed: bool) -> bool {
    !dismissed && if keyboard { focused } else { rested }
}

/// The explanation first, then the second line: a lock reason or live values.
fn description(text: &str, then: Option<&str>) -> SharedString {
    match then {
        Some(then) => format!("{text}\n{then}").into(),
        None => text.to_owned().into(),
    }
}

#[derive(gpui_kit::IntoElement)]
pub struct Explain {
    id: ElementId,
    label: SharedString,
    text: SharedString,
    then: Option<SharedString>,
    child: AnyElement,
    tab_stop: bool,
    above: bool,
    area: Option<Area>,
}

/// Wraps `child`, a control named `label`, with its explanation `text`.
pub fn explain(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    text: impl Into<SharedString>,
    child: impl IntoElement,
) -> Explain {
    Explain {
        id: id.into(),
        label: label.into(),
        text: text.into(),
        then: None,
        child: child.into_any_element(),
        tab_stop: false,
        above: false,
        area: None,
    }
}

impl Explain {
    /// A line shown and read after the explanation.
    pub fn then(mut self, line: impl Into<SharedString>) -> Self {
        self.then = Some(line.into());
        self
    }

    /// For a child that cannot take focus itself: it becomes one tab stop.
    pub fn tab_stop(mut self) -> Self {
        self.tab_stop = true;
        self
    }

    /// Show the text above the control when there is room.
    pub fn above(mut self) -> Self {
        self.above = true;
        self
    }

    /// Keep the text clear of `area`, which is larger than the child.
    pub fn clear_of(mut self, area: Area) -> Self {
        self.area = Some(area);
        self
    }
}

impl RenderOnce for Explain {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tab_stop = self.tab_stop;
        let state = window.use_keyed_state(self.id.clone(), cx, |_, _| State::default());
        let focus = window
            .use_keyed_state((self.id.clone(), "focus"), cx, |_, cx| {
                cx.focus_handle().tab_stop(tab_stop)
            })
            .read(cx)
            .clone();
        let own_area = window
            .use_keyed_state((self.id.clone(), "area"), cx, |_, _| Area::default())
            .read(cx)
            .clone();
        let focused = focus.contains_focused(window, cx);
        let keyboard = window.last_input_was_keyboard();
        if keyboard && !focused {
            state.update(cx, |state, _| state.dismissed = false);
        }
        let State {
            rested, dismissed, ..
        } = *state.read(cx);
        let text = description(&self.text, self.then.as_deref());
        let area = self.area.unwrap_or_else(|| own_area.clone()).get();
        // A control scrolled out of the window keeps its text to itself.
        let on_screen = area.intersects(&Bounds {
            origin: Default::default(),
            size: window.viewport_size(),
        });
        let wanted = visible(keyboard, focused, rested, dismissed);
        let popup =
            (on_screen && wanted).then(|| popup(area, self.above, text.clone(), window, cx));
        let ring = tab_stop && keyboard && focused;
        let theme = cx.theme();

        let moved = state.clone();

        div()
            .id(self.id)
            .track_focus(&focus)
            .role(Role::Group)
            .aria_label(self.label)
            .aria_description(text)
            .relative()
            // One column, so the child fills the wrapper as it would the parent.
            .grid()
            .grid_cols(1)
            .min_w_0()
            .on_hover(hover_listener(state.clone()))
            .on_key_down(move |event, _, cx| {
                if event.keystroke.key == "escape" {
                    state.update(cx, |state, cx| {
                        state.dismissed = true;
                        cx.notify();
                    });
                }
            })
            .on_prepaint(move |bounds, _, cx| {
                // The text was placed from the last frame. A control that has
                // moved since, by a scroll for example, needs one more.
                if own_area.replace(bounds) != bounds && wanted {
                    let state = moved.clone();
                    cx.defer(move |cx| state.update(cx, |_, cx| cx.notify()));
                }
            })
            .child(self.child)
            // Drawn over the child so that focus does not move anything.
            .when(ring, |wrapper| {
                wrapper.child(
                    div()
                        .absolute()
                        .top(-FOCUS_RING)
                        .bottom(-FOCUS_RING)
                        .left(-FOCUS_RING)
                        .right(-FOCUS_RING)
                        .rounded(theme.radius_lg)
                        .border_2()
                        .border_color(theme.ring),
                )
            })
            .children(popup)
    }
}

fn hover_listener(state: Entity<State>) -> impl Fn(&bool, &mut Window, &mut App) + 'static {
    move |&hovered, _, cx| {
        state.update(cx, |state, cx| {
            if state.hovered != hovered {
                state.hover(hovered, cx);
            }
        });
    }
}

fn popup(
    area: Bounds<Pixels>,
    above: bool,
    text: SharedString,
    window: &mut Window,
    cx: &mut App,
) -> Deferred {
    let (corner, own_corner) = if above {
        (Anchor::TopLeft, Anchor::BottomLeft)
    } else {
        (Anchor::BottomLeft, Anchor::TopLeft)
    };
    let tooltip = Tooltip::new(text)
        .max_w(EXPLANATION_WIDTH)
        .build(window, cx);
    let tooltip = div().debug_selector(|| "explanation".into()).child(tooltip);
    deferred(
        anchored()
            .attach(area, corner)
            .anchor(own_corner)
            .child(tooltip),
    )
}

#[cfg(test)]
mod tests;
