//! The Processor card. Closed, it says what is set and keeps every warning;
//! open, it has the two menus and Apply.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::select::Select;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, SharedString, Window, div};

use super::{
    MENU_HEIGHT, MENU_WIDTH, Menu, OFF_WARNING, SUPPLIES, boost_apply, boost_change, codes,
    left_alone, mode_items, mode_name, refresh, unrestored, warns_off,
};
use crate::components::explain::explain;
use crate::components::explanations::fans as texts;
use crate::components::section::{section_frame, section_header};
use crate::pages::fans::Page;
use crate::pages::fans::apply::write_line;
use crate::service::{self, Setting};
use crate::theme::size::*;

const TITLE: &str = "Processor speed";
/// Said once for both menus. Each mode says more in its menu.
const HELP: &str = "A higher setting is faster, but hotter and louder.";
const LEFT_ALONE: &str = "When control was turned off, the CPU boost mode was left as it is, \
                          because something else had changed it.";

impl Page {
    pub(super) fn processor_card(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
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
            let read = reading.and_then(|reading| super::mode_row(reading[row]));
            menu.follow(read, window, cx);
        }
        let label = SharedString::from(TITLE);
        let header = section_header("processor", label.clone(), self.processor_open)
            .debug_selector(|| "processor-header".into())
            .on_click(cx.listener(|page, _, _, cx| {
                page.processor_open = !page.processor_open;
                cx.notify();
            }));
        let header = explain(("processor", 0usize), label, texts::CPU_BOOST, header);
        let header = self
            .reveal
            .block("processor-header", window, cx)
            .child(header);
        let muted = cx.theme().muted_foreground;
        let body = match read {
            Some(Ok(current)) => self.boost_body(current, window, cx),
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
        section_frame(cx)
            .child(header)
            .child(div().px(SPACE_3).pb(SPACE_2).child(body))
            .into_any_element()
    }

    /// The warnings stay whether the card is open or not.
    fn boost_body(
        &self,
        current: [u32; 2],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(menus) = &self.boost_menus else {
            return div().into_any_element();
        };
        let picked = [menus[0].picked(cx), menus[1].picked(cx)];
        let theme = cx.theme();
        let (muted, warning) = (theme.muted_foreground, theme.warning);
        let open = self.processor_open;
        let off = warns_off(current[0], picked[0].filter(|_| open));
        let left = left_alone(cx).then(|| div().text_color(warning).child(LEFT_ALONE));
        let unrestored = unrestored::line(window, cx);
        let summary = (!open).then(|| {
            div().flex().flex_col().text_color(muted).children(
                (0..SUPPLIES.len())
                    .map(|row| format!("{}: {}", SUPPLIES[row], mode_name(current[row]))),
            )
        });
        let controls = open.then(|| self.boost_controls(current, window, cx));
        div()
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .children(unrestored)
            .children(summary)
            .children(off.then(|| {
                div()
                    .debug_selector(|| "boost-off-warning".into())
                    .text_color(warning)
                    .child(OFF_WARNING)
            }))
            .children(controls)
            .children(write_line(Setting::CpuBoost, cx))
            .children(left.map(|line| line.debug_selector(|| "boost-left-alone".into())))
            .into_any_element()
    }

    fn boost_controls(
        &self,
        current: [u32; 2],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(menus) = &self.boost_menus else {
            return div().into_any_element();
        };
        let picked = [menus[0].picked(cx), menus[1].picked(cx)];
        let muted = cx.theme().muted_foreground;
        let note = |text: String| div().text_size(TYPE_LABEL).text_color(muted).child(text);
        let fields: Vec<_> = (0..SUPPLIES.len())
            .map(|row| {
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
                    .child(note(format!("Now: {}", mode_name(current[row]))))
            })
            .collect();
        let changes: Vec<SharedString> = (0..SUPPLIES.len())
            .filter_map(|row| boost_change(SUPPLIES[row], current[row], picked[row]))
            .map(Into::into)
            .collect();
        let apply = boost_apply(picked, &changes, window, cx);
        div()
            .debug_selector(|| "boost-menus".into())
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .child(note(HELP.to_owned()))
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
            .into_any_element()
    }
}
