//! Lighting page: the lights the computer reports and one card that changes their
//! colour. The effect editor is hidden: the app cannot write effects yet.

mod advice;
mod canvas;
mod change;
#[cfg(test)]
mod change_tests;
mod controls;
mod data;
mod draft;
mod editor;
mod inspector;
mod power_button;
#[cfg(test)]
mod power_tests;
mod sizes;
mod swatches;

use std::collections::HashMap;

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Pixels, Subscription, Window, div};

use crate::components::banner::{BannerKind, banner};
use crate::components::button::secondary_button;
use crate::components::empty::empty_state;
use crate::components::explain::explain;
use crate::components::explanations::lighting as texts;
use crate::components::reveal::Reveal;
use crate::service::Request;
use crate::theme::size::*;
use change::Change;
use controls::Controls;
use data::{Lights, Status};
use draft::{ChainDraft, PowerDraft};
use power_button::PowerCard;

/// Whether the app can write effects. The editor shows only when it can.
const CAN_WRITE_LIGHTS: bool = false;

/// One per part of the page that scrolls.
#[derive(Default)]
struct Reveals {
    /// The whole body, in a window narrow enough to stack it.
    stack: Reveal,
    rail: Reveal,
    strip: Reveal,
    inspector: Reveal,
    /// The middle column, in a window wide enough not to stack.
    main: Reveal,
}

pub struct Page {
    lights: Lights,
    /// Drafts by zone id. A zone gets one when it is first edited.
    drafts: HashMap<u32, ChainDraft>,
    zone: Option<u32>,
    power: PowerDraft,
    /// Whether the steps of the chain are on screen.
    effects_open: bool,
    /// [`CAN_WRITE_LIGHTS`], which tests of the editor turn on.
    can_write: bool,
    power_card: PowerCard,
    controls: Controls,
    change: Change,
    reveals: Reveals,
    _service: Subscription,
}

/// The widths and spacing for the current window.
#[derive(Clone, Copy)]
struct Layout {
    stacked: bool,
    gap: Pixels,
    rail: Pixels,
    inspector: Pixels,
    strip: Pixels,
}

impl Layout {
    fn for_width(width: Pixels) -> Self {
        let wide = width >= WIDE_WINDOW;
        let stacked = width < sizes::STACKED_BELOW;
        let pick = |normal, large| if wide { large } else { normal };
        Self {
            stacked,
            gap: pick(SPACE_3, SPACE_4),
            rail: if stacked {
                sizes::RAIL_NARROW
            } else {
                pick(sizes::RAIL, sizes::RAIL_WIDE)
            },
            inspector: pick(sizes::INSPECTOR, sizes::INSPECTOR_WIDE),
            strip: pick(sizes::STRIP, sizes::STRIP_WIDE),
        }
    }
}

impl Page {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let service = crate::service::state(cx);
        let watch = cx.observe_in(&service, window, |page, _, window, cx| {
            page.follow(window, cx);
        });
        let mut page = Self {
            lights: Lights::default(),
            drafts: HashMap::new(),
            zone: None,
            power: PowerDraft::default(),
            effects_open: false,
            can_write: CAN_WRITE_LIGHTS,
            power_card: PowerCard::new(window, cx),
            controls: Controls::new(window, cx),
            change: Change::new(window, cx),
            reveals: Reveals::default(),
            _service: watch,
        };
        page.refresh(cx);
        page.follow(window, cx);
        page
    }

    /// Asks the service to read the lights again.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        crate::service::send(Request::ReadLighting, cx);
    }

    /// Takes over what the service last read. The service also reports fan and
    /// sensor readings, which must not reset the controls here.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.send_waiting_lights(cx);
        // The change card reads the service itself.
        cx.notify();
        let lighting = crate::service::state(cx).read(cx).lighting();
        let lights = Lights::new(
            lighting.loading(),
            lighting.inventory(),
            lighting.error().map(|error| error.as_ref()),
        );
        if lights == self.lights {
            return;
        }
        self.lights = lights;
        self.keep_zone_valid();
        self.sync_controls(window, cx);
    }

    fn keep_zone_valid(&mut self) {
        let zones = self.lights.inventory.iter().flat_map(|i| &i.zones);
        let ids: Vec<u32> = zones.map(|zone| zone.id).collect();
        if !self.zone.is_some_and(|zone| ids.contains(&zone)) {
            self.zone = ids.first().copied();
        }
    }

    fn zone_draft(&self) -> Option<ChainDraft> {
        let zone = self.zone?;
        Some(self.drafts.get(&zone).cloned().unwrap_or_default())
    }

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let loading = self.lights.status == Status::Loading;
        let refresh = secondary_button("lighting-refresh", "Refresh", cx)
            .loading(loading)
            .on_click(cx.listener(|page, _, _, cx| page.refresh(cx)));
        div()
            .h(sizes::HEADER_HEIGHT)
            .flex_none()
            .flex()
            .items_center()
            .justify_end()
            .gap(SPACE_3)
            .child(explain(
                "explain-refresh",
                "Refresh",
                texts::REFRESH,
                refresh,
            ))
    }

    fn banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let message = match &self.lights.status {
            Status::Unavailable => "Hardware tool not found".into(),
            Status::Failed(message) => message.clone(),
            _ => return None,
        };
        let retry = secondary_button("lighting-retry", "Retry", cx)
            .on_click(cx.listener(|page, _, _, cx| page.refresh(cx)));
        let retry = explain("explain-retry", "Retry", texts::RETRY, retry).into_any_element();
        Some(banner(BannerKind::Error, message, Some(retry), cx).into_any_element())
    }

    /// The states that take the whole page.
    fn full_page(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let icon = gpui_kit::assets::IconName::Lightbulb;
        match self.lights.status {
            Status::NoDevice => Some(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(div().w_full().h(sizes::MESSAGE_HEIGHT).child(empty_state(
                        icon,
                        "No lights found",
                        "Connect a supported light device, then detect again.",
                        cx,
                    )))
                    .child(explain(
                        "explain-detect",
                        "Detect",
                        texts::DETECT,
                        secondary_button("lighting-detect", "Detect", cx)
                            .on_click(cx.listener(|page, _, _, cx| page.refresh(cx))),
                    ))
                    .into_any_element(),
            ),
            Status::Unsafe => Some(
                empty_state(
                    icon,
                    "Lighting is unavailable",
                    "It cannot be read on this computer without risking a change to the lights.",
                    cx,
                )
                .into_any_element(),
            ),
            _ => None,
        }
    }

    fn body(&mut self, layout: Layout, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if let Some(state) = self.full_page(cx) {
            return state;
        }
        if self.lights.inventory.is_none() {
            return match self.lights.status {
                Status::Loading => canvas::loading(layout).into_any_element(),
                // The banner above says why and offers a retry.
                _ => empty_state(
                    gpui_kit::assets::IconName::Lightbulb,
                    "No light data",
                    "Nothing has been read yet.",
                    cx,
                )
                .into_any_element(),
            };
        }
        // Zones are what the editor works on: without it a pick changes nothing.
        let rail = self
            .can_write
            .then(|| self.zone_rail(layout, window, cx).into_any_element());
        let grid = self.light_grid(cx).into_any_element();
        let strip = self.can_write.then(|| {
            let strip = self.strip(layout, window, cx).into_any_element();
            if !layout.stacked {
                return strip;
            }
            let block = self.reveals.stack.block("reveal-strip", window, cx);
            block.flex_none().child(strip).into_any_element()
        });
        // Stacked, the whole body scrolls; otherwise the middle column does.
        let cards = if layout.stacked {
            self.reveals.stack.clone()
        } else {
            self.reveals.main.clone()
        };
        let change = self.change_card(cx).map(|card| {
            let block = cards.block("reveal-change", window, cx);
            block.flex_none().child(card).into_any_element()
        });
        let power = self.power_button_section(cx).map(|section| {
            let block = cards.block("reveal-power-button", window, cx);
            block.flex_none().child(section).into_any_element()
        });
        let inspector = self
            .can_write
            .then(|| self.inspector(layout, window, cx))
            .flatten();
        let main = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(layout.gap)
            .children(change)
            .children(power)
            .child(
                cards
                    .block("reveal-grid", window, cx)
                    .flex_none()
                    .child(grid),
            )
            .children(strip);
        // With the editor, the canvas and the strip share the height instead.
        let main = main
            .id("lighting-main")
            .when(!layout.stacked && !self.can_write, |main| {
                main.track_scroll(&self.reveals.main.scroll)
                    .overflow_y_scroll()
            });
        let columns = div().flex().gap(layout.gap).children(rail).child(main);
        if layout.stacked {
            div()
                .id("lighting-stack")
                .track_scroll(&self.reveals.stack.scroll)
                .size_full()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(layout.gap)
                .child(columns.flex_none())
                .children(inspector.map(|panel| div().flex_none().child(panel)))
                .into_any_element()
        } else {
            columns.h_full().children(inspector).into_any_element()
        }
    }
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = Layout::for_width(window.viewport_size().width);
        let padding = if layout.gap == SPACE_4 {
            SPACE_5
        } else {
            SPACE_4
        };
        let banner = self.banner(cx);
        let body = self.body(layout, window, cx);
        div().size_full().flex().flex_col().children(banner).child(
            div()
                .flex_1()
                .min_h_0()
                .p(padding)
                .flex()
                .flex_col()
                .gap(layout.gap)
                .child(self.header(cx))
                .child(div().flex_1().min_h_0().child(body)),
        )
    }
}

#[cfg(test)]
mod tests;
