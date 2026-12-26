//! The curve plot: drawing, pointer and keyboard.

use alien_core::CurvePoint;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    Bounds, Context, Hsla, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels,
    Point, Window, canvas, div, px, relative,
};

use super::draft::Command;
use super::paint::{Line, Marker, Scene, paint};
use super::{Page, geometry, series_color};
use crate::theme::{self, size::*};

const MARGIN_LEFT: Pixels = px(48.);
const MARGIN_BOTTOM: Pixels = px(36.);
const MARGIN_RIGHT: Pixels = px(16.);
const HIT_RADIUS: f32 = 12.;
const MIN_HEIGHT: Pixels = px(240.);
/// How far the pointer travels before a press on a point becomes a drag.
const DRAG_THRESHOLD: f32 = 4.;

/// A point being moved with the pointer.
pub(super) struct Drag {
    index: usize,
    pressed_at: Point<Pixels>,
    target: CurvePoint,
    moved: bool,
}

fn boost_axis(color: Hsla) -> impl IntoElement {
    div()
        .w(MARGIN_LEFT)
        .relative()
        .text_size(TYPE_LABEL)
        .text_color(color)
        .children((0..=10).step_by(2).map(|tick| {
            div()
                .absolute()
                .right(SPACE_2)
                .top(relative(1. - tick as f32 / 10.))
                .mt(-SPACE_2)
                .child((tick * 10).to_string())
        }))
}

fn temperature_axis(color: Hsla) -> impl IntoElement {
    div()
        .h(MARGIN_BOTTOM)
        .ml(MARGIN_LEFT)
        .relative()
        .text_size(TYPE_LABEL)
        .text_color(color)
        .children((0..=10).map(|tick| {
            div()
                .absolute()
                .left(relative(tick as f32 / 10.))
                .ml(-SPACE_2)
                .whitespace_nowrap()
                .child((tick * 10).to_string())
        }))
        .child(
            div()
                .absolute()
                .top(SPACE_4)
                .left_0()
                .child("Temperature (°C) across, boost (%) up"),
        )
}

impl Page {
    pub(super) fn plot(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let area = self.plot_area(window, cx);
        div()
            .flex_1()
            .min_h(MIN_HEIGHT)
            .flex()
            .flex_col()
            .pt(SPACE_3)
            .pr(MARGIN_RIGHT)
            .child(div().flex_1().flex().child(boost_axis(muted)).child(area))
            .child(temperature_axis(muted))
    }

    fn plot_area(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.plot_focus.is_focused(window);
        let ring = cx.theme().ring;
        let border = cx.theme().border;
        let scene = self.scene(cx);
        let store = self.plot_bounds.clone();
        div()
            .id("curve-plot")
            .track_focus(&self.plot_focus)
            .flex_1()
            .relative()
            .border_1()
            .border_color(border)
            .on_key_down(cx.listener(Self::on_key))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_press))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_secondary_press))
            .on_mouse_move(cx.listener(Self::on_drag))
            .on_hover(cx.listener(|page, hovered: &bool, _, cx| {
                if !hovered {
                    page.hover = None;
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|page, _, window, cx| page.end_drag(window, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|page, _, window, cx| page.end_drag(window, cx)),
            )
            .child(
                canvas(
                    move |bounds, _, _| store.set(bounds),
                    move |bounds, (), window, _| paint(&scene, bounds, window),
                )
                .size_full(),
            )
            // Drawn over the plot so that focus does not move anything.
            .when(focused, |plot| {
                plot.child(
                    div()
                        .absolute()
                        .top(-FOCUS_RING)
                        .bottom(-FOCUS_RING)
                        .left(-FOCUS_RING)
                        .right(-FOCUS_RING)
                        .border_2()
                        .border_color(ring),
                )
            })
    }

    fn scene(&self, cx: &Context<Self>) -> Scene {
        let draft = &self.draft;
        let preview = self.drag_preview();
        let lines = draft
            .active_sensors()
            .map(|(sensor, curve)| {
                let selected = draft.sensor == Some(sensor);
                let points = match &preview {
                    Some(preview) if selected => preview.points().to_vec(),
                    _ => curve.points().to_vec(),
                };
                Line {
                    points,
                    color: series_color(sensor, cx),
                    selected,
                }
            })
            .collect();
        let demanded = draft.demanded_boost(|sensor| self.temperature(sensor));
        let markers = draft
            .active_sensors()
            .filter_map(|(sensor, curve)| {
                let degrees = self.temperature(sensor)?;
                let boost = curve.boost_at(degrees);
                Some(Marker {
                    at: CurvePoint::new(degrees.min(100), boost),
                    color: series_color(sensor, cx),
                    winning: demanded == Some(boost),
                })
            })
            .collect();
        Scene {
            applied: self.applied_boost(),
            lines,
            markers,
            selected_point: draft.point,
            grid: theme::tokens(cx).text_faint.opacity(0.2),
            ring: cx.theme().ring,
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let command = Command::from_key(
            &stroke.key,
            stroke.modifiers.control,
            stroke.modifiers.shift,
        );
        let Some(command) = command else {
            return;
        };
        cx.stop_propagation();
        if command == Command::Discard {
            self.ask_to_discard(window, cx);
        } else {
            let result = self.draft.run(command);
            self.after_edit(result, window, cx);
        }
    }

    /// The pointer as a position inside the plot, and the plot's size.
    fn local(&self, pointer: Point<Pixels>) -> Option<((f32, f32), (f32, f32))> {
        let bounds: Bounds<Pixels> = self.plot_bounds.get();
        let size = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
        let at = pointer - bounds.origin;
        (size.0 > 0. && size.1 > 0.).then_some(((at.x.as_f32(), at.y.as_f32()), size))
    }

    fn handle_at(&self, pointer: Point<Pixels>) -> Option<usize> {
        let (at, size) = self.local(pointer)?;
        geometry::hit(self.draft.curve()?.points(), at, size, HIT_RADIUS)
    }

    fn value_at(&self, pointer: Point<Pixels>) -> Option<CurvePoint> {
        let (at, size) = self.local(pointer)?;
        Some(geometry::value(at.0 / size.0, at.1 / size.1))
    }

    fn on_press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.plot_focus.focus(window, cx);
        if let Some(index) = self.handle_at(event.position) {
            self.draft.point = index;
            self.drag = self.value_at(event.position).map(|target| Drag {
                index,
                pressed_at: event.position,
                target,
                moved: false,
            });
            self.after_edit(Ok(()), window, cx);
        } else if let Some(at) = self.value_at(event.position) {
            let result = self.draft.add(at);
            self.after_edit(result, window, cx);
        }
    }

    fn on_secondary_press(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(index) = self.handle_at(event.position) {
            let result = self.draft.remove(index);
            self.after_edit(result, window, cx);
        }
    }

    fn on_drag(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let value = self.value_at(event.position);
        self.hover = value;
        let held = event.pressed_button == Some(MouseButton::Left);
        match (&mut self.drag, value) {
            (Some(drag), Some(target)) if held => {
                let travel = event.position - drag.pressed_at;
                if travel.x.as_f32().hypot(travel.y.as_f32()) >= DRAG_THRESHOLD {
                    drag.moved = true;
                }
                drag.target = target;
            }
            (Some(_), _) => self.end_drag(window, cx),
            _ => {}
        }
        cx.notify();
    }

    /// The curve as it would be if the drag ended now.
    fn drag_preview(&self) -> Option<alien_core::FanCurve> {
        let drag = self.drag.as_ref()?;
        let mut preview = alien_core::CurveEditor::new(self.draft.curve()?.clone());
        if drag.moved {
            preview.move_point(drag.index, drag.target).ok()?;
        }
        Some(preview.curve().clone())
    }

    /// A drag is one undo step, so the curve changes only here.
    fn end_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(drag) = self.drag.take().filter(|drag| drag.moved) {
            let result = self.draft.move_to(drag.index, drag.target);
            self.after_edit(result, window, cx);
        }
    }
}
