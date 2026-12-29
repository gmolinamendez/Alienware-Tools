//! The right column, and its Processor card: CPU boost mode plugged in and on
//! battery.

mod unrestored;

use std::rc::Rc;

use alien_core::{CpuBoost, CpuBoostMode};
use gpui_kit::component::select::{SearchableVec, Select, SelectEvent, SelectItem, SelectState};
use gpui_kit::component::{ActiveTheme as _, IndexPath};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Entity, Pixels, SharedString, Subscription, Window, div, px,
};

use super::apply::{Change, apply_button, cooling, write_line};
use super::menu_item::ModeItem;
use super::{Data, Page};
use crate::components::button::secondary_button;
use crate::components::card::{CardState, card};
use crate::components::explain::explain;
use crate::components::explanations::fans as texts;
use crate::components::locked::locked_control;
use crate::service::{self, Phase, Request, Setting};
use crate::theme::size::*;

const COLUMN_WIDTH: Pixels = px(244.);
const WIDE_COLUMN_WIDTH: Pixels = px(312.);
/// Wider than the column, so that an explanation fits in two lines.
pub(super) const MENU_WIDTH: Pixels = px(320.);
pub(super) const MENU_HEIGHT: Pixels = px(360.);
const OFF_WARNING: &str = "Off while plugged in makes the PC much slower under load.";

pub(super) type Options<I> = SearchableVec<I>;

fn mode_items() -> Vec<ModeItem> {
    MODES
        .map(|(name, sentence)| ModeItem::new(name, sentence))
        .into()
}

/// In the order of the Windows codes, so a code is also a menu row.
const MODES: [(&str, &str); 5] = [
    (
        "Off",
        "Never above base speed: coolest and quietest, and slower under load.",
    ),
    (
        "Enabled",
        "May go above base speed: faster under load, with more heat and fan noise.",
    ),
    (
        "Aggressive",
        "Asks for the most speed: the most heat and noise. Some processors treat it as Enabled.",
    ),
    (
        "Efficient",
        "Windows documents it as Enabled: faster, warmer and louder than Off.",
    ),
    (
        "Efficient aggressive",
        "Windows documents it as Aggressive: the most heat and noise.",
    ),
];
/// The name of a Windows code, which may be one the menu does not offer.
fn boost_name(code: u32) -> String {
    let named = usize::try_from(code).ok().and_then(|code| MODES.get(code));
    named.map_or_else(|| format!("mode {code}"), |(name, _)| (*name).to_owned())
}

const LEFT_ALONE: &str = "When control was turned off, the CPU boost mode was left as it is, \
                          because something else had changed it.";
const CHOOSE_BOTH: &str = "Choose a mode for both first.";
const WRITING: &str = "The CPU boost mode is being written.";
const SUPPLIES: [&str; 2] = ["Plugged in", "On battery"];

/// A menu that keeps the user's pick while readings arrive.
pub(super) struct Menu<I: SelectItem + 'static = SharedString> {
    pub(super) state: Entity<SelectState<Options<I>>>,
    /// The row the machine reported when last looked at.
    read: Option<usize>,
    _changed: Subscription,
}

impl<I: SelectItem + 'static> Menu<I> {
    pub(super) fn new(items: Vec<I>, window: &mut Window, cx: &mut Context<Page>) -> Self {
        let state = cx.new(|cx| SelectState::new(SearchableVec::new(items), None, window, cx));
        let changed = cx.subscribe(&state, |_, _, _: &SelectEvent<Options<I>>, cx| cx.notify());
        Self {
            state,
            read: None,
            _changed: changed,
        }
    }

    pub(super) fn picked(&self, cx: &Context<Page>) -> Option<usize> {
        self.state
            .read(cx)
            .selected_index(cx)
            .map(|index| index.row)
    }

    /// Follows a new reading unless the user has picked something else.
    pub(super) fn follow(
        &mut self,
        read: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Page>,
    ) {
        if read == self.read {
            return;
        }
        if self.picked(cx) == self.read {
            let row = read.map(|row| IndexPath::default().row(row));
            self.state
                .update(cx, |state, cx| state.set_selected_index(row, window, cx));
        }
        self.read = read;
    }
}

fn mode_row(code: u32) -> Option<usize> {
    CpuBoostMode::from_code(code).map(|mode| usize::from(mode.code()))
}

/// Windows has codes the menu does not offer; they are shown by number.
pub(super) fn mode_name(code: u32) -> String {
    mode_row(code).and_then(|row| MODES.get(row)).map_or_else(
        || format!("Other setting ({code})"),
        |mode| mode.0.to_owned(),
    )
}

/// What applying would change, if anything.
pub(super) fn boost_change(supply: &str, current: u32, picked: Option<usize>) -> Option<String> {
    let (name, _) = MODES.get(picked?)?;
    (mode_row(current) != picked).then(|| format!("{supply}: {} → {name}", mode_name(current)))
}

/// Both modes to write. A supply showing a mode the menu does not offer has
/// to be chosen first: nothing is put in its place.
pub(super) fn boost_request(picked: [Option<usize>; 2]) -> Option<(CpuBoostMode, CpuBoostMode)> {
    let mode = |row: Option<usize>| CpuBoostMode::from_code(u32::try_from(row?).ok()?);
    Some((mode(picked[0])?, mode(picked[1])?))
}

/// Whether Off is set, or about to be, while plugged in.
pub(super) fn warns_off(current: u32, picked: Option<usize>) -> bool {
    current == u32::from(CpuBoostMode::Disabled.code()) || picked == Some(0)
}

impl Page {
    pub(super) fn tuning_column(
        &mut self,
        data: &Data,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let width = if window.viewport_size().width >= WIDE_WINDOW {
            WIDE_COLUMN_WIDTH
        } else {
            COLUMN_WIDTH
        };
        div()
            .w(width)
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .child(self.processor_card(window, cx))
            .when(offers_overclocking(data, cx), |column| {
                column.child(
                    div()
                        .debug_selector(|| "overclocking-card".into())
                        .child(self.overclocking_card(data, window, cx)),
                )
            })
    }

    fn processor_card(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let menus = self
            .boost_menus
            .get_or_insert_with(|| SUPPLIES.map(|_| Menu::new(mode_items(), window, cx)));
        let read = service::state(cx)
            .read(cx)
            .control()
            .cpu_boost()
            .map(|boost| {
                boost
                    .as_ref()
                    .map(codes)
                    .map_err(|error| format!("CPU boost mode could not be read: {error}"))
            });
        let reading = read.as_ref().and_then(|read| read.as_ref().ok().copied());
        for (row, menu) in menus.iter_mut().enumerate() {
            let read = reading.and_then(|reading| mode_row(reading[row]));
            menu.follow(read, window, cx);
        }
        let muted = cx.theme().muted_foreground;
        let body = match read {
            Some(Ok(current)) => self.boost_controls(current, window, cx),
            Some(Err(problem)) => div()
                .flex()
                .flex_col()
                .gap(SPACE_2)
                .text_color(muted)
                .child(problem)
                .child(refresh(cx))
                .into_any_element(),
            None => div().text_color(muted).child("Reading…").into_any_element(),
        };
        card("Processor", CardState::Ready(body), cx).into_any_element()
    }

    fn boost_controls(
        &self,
        current: [u32; 2],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::AnyElement {
        let Some(menus) = &self.boost_menus else {
            return div().into_any_element();
        };
        let picked = [menus[0].picked(cx), menus[1].picked(cx)];
        let theme = cx.theme();
        let (muted, warning) = (theme.muted_foreground, theme.warning);
        let note = |text: String| div().text_size(TYPE_LABEL).text_color(muted).child(text);
        let fields: Vec<_> = (0..SUPPLIES.len())
            .map(|row| {
                let sentence = picked[row].and_then(|mode| MODES.get(mode));
                // Right under the menu it is about.
                let off = (row == 0 && warns_off(current[0], picked[0]))
                    .then(|| div().text_color(warning).child(OFF_WARNING));
                self.reveal
                    .block(("boost", row), window, cx)
                    .flex()
                    .flex_col()
                    .gap(SPACE_1)
                    .child(SUPPLIES[row])
                    .child(explain(
                        ("explain-boost", row),
                        SUPPLIES[row],
                        texts::CPU_BOOST,
                        Select::new(&menus[row].state)
                            .accessibility_label(SUPPLIES[row])
                            .menu_width(MENU_WIDTH)
                            .menu_max_h(MENU_HEIGHT),
                    ))
                    .children(sentence.map(|mode| note(mode.1.to_owned())))
                    .children(off)
                    .child(note(format!("Now: {}", mode_name(current[row]))))
            })
            .collect();
        let changes: Vec<SharedString> = (0..SUPPLIES.len())
            .filter_map(|row| boost_change(SUPPLIES[row], current[row], picked[row]))
            .map(Into::into)
            .collect();
        let apply = boost_apply(picked, &changes, window, cx);
        let left = left_alone(cx).then(|| div().text_color(warning).child(LEFT_ALONE));
        let unrestored = unrestored::line(window, cx);
        div()
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .children(unrestored)
            .children(fields)
            .children(changes.into_iter().map(|change| div().child(change)))
            .child(
                self.reveal
                    .block("apply-boost-row", window, cx)
                    .flex()
                    .flex_wrap()
                    .gap(SPACE_2)
                    .child(apply)
                    .child(refresh(cx)),
            )
            .children(write_line(Setting::CpuBoost, cx))
            .children(left.map(|line| line.debug_selector(|| "boost-left-alone".into())))
            .into_any_element()
    }
}

/// Unavailable while a write runs, or with a supply left to choose.
fn boost_apply(
    picked: [Option<usize>; 2],
    changes: &[SharedString],
    window: &mut Window,
    cx: &mut Context<Page>,
) -> AnyElement {
    let request = boost_request(picked);
    let writing = service::state(cx).read(cx).control().boost_writing();
    let lock = if !cooling(cx).on {
        None
    } else if writing {
        Some(WRITING)
    } else if request.is_none() && !changes.is_empty() {
        Some(CHOOSE_BOTH)
    } else {
        None
    };
    if let Some(why) = lock {
        return locked_control("apply-boost", "Apply", why, window, cx).into_any_element();
    }
    let change = request
        .filter(|_| !changes.is_empty())
        .map(|(plugged_in, on_battery)| Change {
            action: "Apply CPU boost mode",
            lines: changes.to_vec(),
            request: Rc::new(move || Request::ApplyCpuBoost {
                plugged_in,
                on_battery,
            }),
        });
    apply_button("apply-boost", "Apply", change, window, cx)
}

/// Whether turning control off last found a boost mode it had not set.
fn left_alone(cx: &App) -> bool {
    let service = service::state(cx);
    let control = service.read(cx).control();
    let left = matches!(control.disable_result(), Some(Ok(report)) if report.cpu_boost_left);
    left && control.phase() == Phase::Off
}

/// The card shows only where it can do something.
fn offers_overclocking(data: &Data, cx: &App) -> bool {
    let capabilities = &data.capabilities;
    cooling(cx).overclocking && (capabilities.tcc || capabilities.xmp)
}

fn refresh(cx: &mut Context<Page>) -> impl IntoElement + use<> {
    secondary_button("refresh-boost", "Refresh", cx)
        .on_click(cx.listener(|_, _, _, cx| service::send(Request::ReadCpuBoost, cx)))
}

fn codes(boost: &CpuBoost) -> [u32; 2] {
    [boost.plugged_in, boost.on_battery]
}
