//! The Overclocking card: CPU temperature limit and XMP profile. Each is
//! applied on its own, after its own confirmation, and stays when control is
//! turned off.

mod limit;

use std::cell::Cell;
use std::rc::Rc;

use alien_core::{TccReading, XmpProfile};
use gpui_kit::component::select::Select;
use gpui_kit::component::{ActiveTheme as _, IndexPath};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, SharedString, Window, div};

use super::apply::{Change, apply_button, cooling, write_line};
use super::processor::Menu;
use super::{Data, Page};
use crate::components::button::secondary_button;
use crate::components::card::{CardState, card};
use crate::components::explain::explain;
use crate::components::explanations::fans as texts;
use crate::components::locked::locked_control;
use crate::service::{self, Request, Setting};
use crate::theme::size::*;

use limit::LimitField;
#[cfg(test)]
pub(super) use limit::{Entry, typed_limit};

const LIMIT_HELP: &str = "The CPU slows itself down when it reaches this temperature. \
                          Lower is cooler and quieter, but slower.";
const LOWEST_UNKNOWN: &str = "The lowest value is not known yet. A value your PC does not support \
                              is refused, nothing changes, and the refusal names the range.";
const XMP_HELP: &str = "Runs the memory at its faster rated speed. A wrong profile can stop the \
                        computer from starting normally.";
const LIMIT_STAYS: &str = "The limit stays after control is turned off. Whether it stays after a \
                           restart is not known.";
const PROFILE_STAYS: &str = "The profile stays after control is turned off. It is set in the \
                             computer's firmware; whether it stays after a restart is not known.";
const BOOT_WARNING: &str = "A wrong memory profile can stop the computer from starting normally. \
                            The app cannot put it back then; that may take a reset of the \
                            firmware settings.";
const PROFILES: [&str; 3] = ["Off", "Profile 1", "Profile 2"];

pub(super) fn limit_change(current: u8, picked: Option<u8>) -> Option<String> {
    let picked = picked.filter(|&picked| picked != current)?;
    Some(format!(
        "Set the CPU temperature limit: {current} → {picked} °C"
    ))
}

pub(super) fn profile_change(current: u8, picked: Option<usize>) -> Option<String> {
    let from = PROFILES.get(usize::from(current))?;
    let to = PROFILES.get(picked?)?;
    (from != to).then(|| format!("Set the XMP memory profile: {from} → {to}"))
}

/// What the confirmation says about a new temperature limit.
pub(super) fn limit_lines(change: String, current: u8) -> Vec<SharedString> {
    let back = format!("To put it back, set {current} °C and apply it again.");
    vec![change.into(), LIMIT_STAYS.into(), back.into()]
}

/// What the confirmation says about another memory profile.
pub(super) fn profile_lines(change: String, current: u8) -> Vec<SharedString> {
    let old = PROFILES.get(usize::from(current)).copied();
    let back = old.map(|old| format!("To put it back, choose {old} and apply it again."));
    let lines = [change.into(), PROFILE_STAYS.into()].into_iter();
    lines
        .chain(back.map(Into::into))
        .chain([BOOT_WARNING.into()])
        .collect()
}

#[derive(Default)]
pub(super) struct Overclocking {
    pub(super) limit: Option<LimitField>,
    pub(super) profile: Option<Menu>,
    /// What the machine held before the first change confirmed here.
    pub(super) limit_before: Rc<Cell<Option<u8>>>,
    pub(super) profile_before: Rc<Cell<Option<u8>>>,
}

impl Overclocking {
    fn follow(&mut self, data: &Data, window: &mut Window, cx: &mut Context<Page>) {
        let profile = self
            .profile
            .get_or_insert_with(|| Menu::new(PROFILES.map(Into::into).into(), window, cx));
        profile.follow(data.snapshot.xmp_profile.map(usize::from), window, cx);
        let Some(TccReading { current, max }) = data.snapshot.tcc else {
            return;
        };
        let range = cooling(cx).tcc_range;
        match &mut self.limit {
            Some(limit) => limit.follow(current, max, range, window, cx),
            None => self.limit = Some(LimitField::new(current, max, range, window, cx)),
        }
    }
}

impl Page {
    pub(super) fn overclocking_card(
        &mut self,
        data: &Data,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut state = std::mem::take(&mut self.overclocking);
        state.follow(data, window, cx);
        self.overclocking = state;
        let limit = data
            .capabilities
            .tcc
            .then(|| self.limit_section(data, window, cx));
        let profile = data
            .capabilities
            .xmp
            .then(|| self.profile_section(data, window, cx));
        let again = enable_again(cx).then(|| {
            div()
                .debug_selector(|| "enable-again".into())
                .text_color(cx.theme().warning)
                .child(ENABLE_AGAIN)
        });
        let body = div()
            .flex()
            .flex_col()
            .gap(SPACE_4)
            .children(again)
            .children(limit)
            .children(profile)
            .into_any_element();
        card("Overclocking", CardState::Ready(body), cx).into_any_element()
    }

    fn limit_section(
        &self,
        data: &Data,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (Some(tcc), Some(limit)) = (data.snapshot.tcc, &self.overclocking.limit) else {
            return muted("The temperature limit could not be read.", cx);
        };
        let picked = limit.picked(cx);
        let change = limit_change(tcc.current, picked);
        let before = self.overclocking.limit_before.clone();
        let request = change.clone().zip(picked).map(|(line, celsius)| Change {
            action: "Set temperature limit",
            lines: limit_lines(line, tcc.current),
            request: Rc::new(move || {
                before.set(before.get().or(Some(tcc.current)));
                Request::ApplyTcc { celsius }
            }),
        });
        let apply = guarded_button("apply-limit", "Apply limit", request, window, cx);
        let known = cooling(cx).tcc_range.is_some();
        let back = self.limit_back(tcc.current, cx);
        let field = self.reveal.block("limit", window, cx).child(explain(
            "explain-limit",
            "Temperature limit",
            texts::TEMPERATURE_LIMIT,
            limit.element(cx),
        ));
        let apply = self
            .reveal
            .block("apply-limit-row", window, cx)
            .child(apply);
        div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .child(field)
            .child(muted(LIMIT_HELP, cx))
            .when(!known, |section| section.child(muted(LOWEST_UNKNOWN, cx)))
            .children(change)
            .child(apply)
            .children(back)
            .children(write_line(Setting::Tcc, cx))
            .into_any_element()
    }

    /// The limit from before, offered while another one is set.
    fn limit_back(&self, current: u8, cx: &mut Context<Self>) -> Option<AnyElement> {
        let old = self.overclocking.limit_before.get()?;
        let button = secondary_button("limit-back", format!("Use {old} °C"), cx).on_click(
            cx.listener(move |page, _, window, cx| {
                if let Some(limit) = &page.overclocking.limit {
                    limit.set(old, window, cx);
                }
            }),
        );
        let line = format!("Before your change: {old} °C.");
        let row = || put_back(line, button.into_any_element(), "limit-back");
        (old != current).then(row)
    }

    fn profile_back(&self, current: u8, cx: &mut Context<Self>) -> Option<AnyElement> {
        let old = self.overclocking.profile_before.get()?;
        let name = *PROFILES.get(usize::from(old))?;
        let button = secondary_button("profile-back", format!("Choose {name}"), cx).on_click(
            cx.listener(move |page, _, window, cx| {
                let Some(menu) = &page.overclocking.profile else {
                    return;
                };
                let row = Some(IndexPath::default().row(old.into()));
                menu.state
                    .update(cx, |state, cx| state.set_selected_index(row, window, cx));
                cx.notify();
            }),
        );
        let line = format!("Before your change: {name}.");
        let row = || put_back(line, button.into_any_element(), "profile-back");
        (old != current).then(row)
    }

    fn profile_section(
        &self,
        data: &Data,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (Some(current), Some(menu)) = (data.snapshot.xmp_profile, &self.overclocking.profile)
        else {
            return muted("The XMP memory profile could not be read.", cx);
        };
        let picked = menu.picked(cx);
        let change = profile_change(current, picked);
        let profile = picked.and_then(|row| XmpProfile::new(u8::try_from(row).ok()?));
        let before = self.overclocking.profile_before.clone();
        let request = change.clone().zip(profile).map(|(line, profile)| Change {
            action: "Set XMP profile",
            lines: profile_lines(line, current),
            request: Rc::new(move || {
                before.set(before.get().or(Some(current)));
                Request::ApplyXmp { profile }
            }),
        });
        let label = "XMP memory profile";
        let back = self.profile_back(current, cx);
        let select = self
            .reveal
            .block("profile", window, cx)
            .flex()
            .flex_col()
            .gap(SPACE_1)
            .child(label)
            .child(explain(
                "explain-profile",
                label,
                texts::MEMORY_PROFILE,
                Select::new(&menu.state).accessibility_label(label),
            ));
        let apply = guarded_button("apply-profile", "Apply profile", request, window, cx);
        let apply = self
            .reveal
            .block("apply-profile-row", window, cx)
            .child(apply);
        div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .child(select)
            .child(muted(XMP_HELP, cx))
            .children(change)
            .child(apply)
            .children(back)
            .children(write_line(Setting::Xmp, cx))
            .into_any_element()
    }
}

fn put_back(line: String, button: AnyElement, name: &'static str) -> AnyElement {
    div()
        .debug_selector(move || name.into())
        .flex()
        .flex_wrap()
        .items_center()
        .gap(SPACE_2)
        .child(div().text_size(TYPE_LABEL).child(line))
        .child(button)
        .into_any_element()
}

fn muted(text: &'static str, cx: &Context<Page>) -> AnyElement {
    div()
        .text_size(TYPE_LABEL)
        .text_color(cx.theme().muted_foreground)
        .child(text)
        .into_any_element()
}

const ENABLE_AGAIN: &str = "Turn control off and on again first.";

/// Control was turned on before overclocking controls were.
fn enable_again(cx: &App) -> bool {
    let service = service::state(cx);
    cooling(cx).on && !service.read(cx).control().guarded_writes()
}

/// An apply button that says beforehand why the service would refuse.
fn guarded_button(
    id: &'static str,
    label: &'static str,
    change: Option<Change>,
    window: &mut Window,
    cx: &mut Context<Page>,
) -> AnyElement {
    if enable_again(cx) {
        return locked_control(id, label, ENABLE_AGAIN, window, cx).into_any_element();
    }
    apply_button(id, label, change, window, cx)
}
