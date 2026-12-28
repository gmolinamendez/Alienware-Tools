//! The Overclocking card: CPU temperature limit and XMP profile. Each is
//! applied on its own, after its own confirmation.

use std::rc::Rc;

use alien_core::XmpProfile;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::select::Select;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, Subscription, Window, div};

use super::apply::{Change, cooling, pending_apply_button, write_line};
use super::processor::Menu;
use super::{Data, Page};
use crate::components::card::{CardState, card};
use crate::components::slider_field::{DraftChanged, SliderField};
use crate::service::{Request, Setting};
use crate::theme::size::*;

const LIMIT_HELP: &str = "The CPU slows itself down when it reaches this temperature. \
                          Lower is cooler and quieter, but slower.";
const ESTIMATE: &str = "The lowest value is an estimate. Your PC refuses a value it does not \
                        support, and nothing changes.";
const XMP_HELP: &str = "Runs the memory at its faster rated speed. It can make the PC \
                        unstable, and may need a restart.";
const PROFILES: [&str; 3] = ["Off", "Profile 1", "Profile 2"];
/// How far below the maximum the slider starts while the range is unknown.
const ESTIMATED_SPAN: u8 = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct TccRange {
    pub(super) min: u8,
    pub(super) max: u8,
    pub(super) estimated: bool,
}

impl TccRange {
    /// The machine reports only the current limit and the maximum.
    pub(super) fn estimate(current: u8, max: u8) -> Self {
        Self {
            // Never above the maximum: the slider would panic.
            min: max
                .saturating_sub(ESTIMATED_SPAN)
                .min(current)
                .max(1)
                .min(max),
            max,
            estimated: true,
        }
    }

    /// The real range, once a refused write has named it.
    pub(super) fn of(current: u8, max: u8, known: Option<(u8, u8)>) -> Self {
        known.map_or_else(
            || Self::estimate(current, max),
            |(min, max)| Self {
                min,
                max,
                estimated: false,
            },
        )
    }
}

pub(super) fn limit_change(current: u8, picked: i32) -> Option<String> {
    (picked != i32::from(current))
        .then(|| format!("Set the CPU temperature limit: {current} → {picked} °C"))
}

pub(super) fn profile_change(current: u8, picked: Option<usize>) -> Option<String> {
    let from = PROFILES.get(usize::from(current))?;
    let to = PROFILES.get(picked?)?;
    (from != to).then(|| format!("Set the XMP memory profile: {from} → {to}"))
}

pub(super) struct LimitField {
    pub(super) range: TccRange,
    pub(super) field: Entity<SliderField>,
    _changed: Subscription,
}

impl LimitField {
    fn new(range: TccRange, value: u8, window: &mut Window, cx: &mut Context<Page>) -> Self {
        let bounds = (range.min.into(), range.max.into());
        let field = cx.new(|cx| {
            SliderField::new("Temperature limit", "°C", bounds, value.into(), window, cx)
        });
        let changed = cx.subscribe(&field, |_, _, _: &DraftChanged, cx| cx.notify());
        Self {
            range,
            field,
            _changed: changed,
        }
    }
}

#[derive(Default)]
pub(super) struct Overclocking {
    pub(super) limit: Option<LimitField>,
    /// The limit the machine reported when last looked at.
    limit_read: Option<u8>,
    pub(super) profile: Option<Menu>,
}

impl Overclocking {
    fn follow(&mut self, data: &Data, window: &mut Window, cx: &mut Context<Page>) {
        let profile = self
            .profile
            .get_or_insert_with(|| Menu::new(PROFILES.map(Into::into).into(), window, cx));
        profile.follow(data.snapshot.xmp_profile.map(usize::from), window, cx);
        let known = cooling(cx).tcc_range;
        let Some(tcc) = data.snapshot.tcc else {
            return;
        };
        let last = self.limit_read.replace(tcc.current);
        let range = TccRange::of(tcc.current, tcc.max, known);
        let same_range = self
            .limit
            .as_ref()
            .is_some_and(|limit| limit.range == range);
        if last == Some(tcc.current) && same_range {
            return;
        }
        match &self.limit {
            // The slider's range is fixed when it is built.
            Some(limit) if limit.range == range => {
                let field = limit.field.clone();
                field.update(cx, |field, cx| {
                    field.set_applied(tcc.current.into(), window, cx);
                });
            }
            old => {
                // A limit the user edited is carried into the new slider.
                let edited = old
                    .as_ref()
                    .map(|limit| limit.field.read(cx).value())
                    .filter(|&value| last.map(i32::from) != Some(value));
                let limit = LimitField::new(range, tcc.current, window, cx);
                if let Some(value) = edited {
                    limit
                        .field
                        .update(cx, |field, cx| field.set_value(value, window, cx));
                }
                self.limit = Some(limit);
            }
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
        let body = if cooling(cx).overclocking {
            let limit = self.limit_section(data, window, cx);
            let profile = self.profile_section(data, window, cx);
            div()
                .flex()
                .flex_col()
                .gap(SPACE_4)
                .child(limit)
                .child(profile)
                .into_any_element()
        } else {
            muted(
                "Turn on Overclocking controls in Settings to change these.",
                cx,
            )
        };
        card("Overclocking", CardState::Ready(body), cx).into_any_element()
    }

    fn limit_section(
        &self,
        data: &Data,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !data.capabilities.tcc {
            return muted("This computer has no temperature limit control.", cx);
        }
        let (Some(tcc), Some(limit)) = (data.snapshot.tcc, &self.overclocking.limit) else {
            return muted("The temperature limit could not be read.", cx);
        };
        let picked = limit.field.read(cx).value();
        let change = limit_change(tcc.current, picked);
        let request = change
            .clone()
            .zip(u8::try_from(picked).ok())
            .map(|(line, celsius)| Change {
                action: "Set temperature limit",
                lines: vec![line.into()],
                request: Rc::new(move || Request::ApplyTcc { celsius }),
            });
        let apply = pending_apply_button("apply-limit", "Apply limit", request, window, cx);
        let field = self
            .reveal
            .block("limit", window, cx)
            .child(limit.field.clone());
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
            .when(limit.range.estimated, |section| {
                section.child(muted(ESTIMATE, cx))
            })
            .children(change)
            .child(apply)
            .children(write_line(Setting::Tcc, cx))
            .into_any_element()
    }

    fn profile_section(
        &self,
        data: &Data,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !data.capabilities.xmp {
            return muted("This computer has no XMP memory profiles.", cx);
        }
        let (Some(current), Some(menu)) = (data.snapshot.xmp_profile, &self.overclocking.profile)
        else {
            return muted("The XMP memory profile could not be read.", cx);
        };
        let picked = menu.picked(cx);
        let change = profile_change(current, picked);
        let profile = picked.and_then(|row| XmpProfile::new(u8::try_from(row).ok()?));
        let request = change.clone().zip(profile).map(|(line, profile)| Change {
            action: "Set XMP profile",
            lines: vec![line.into()],
            request: Rc::new(move || Request::ApplyXmp { profile }),
        });
        let label = "XMP memory profile";
        let select = self
            .reveal
            .block("profile", window, cx)
            .flex()
            .flex_col()
            .gap(SPACE_1)
            .child(label)
            .child(Select::new(&menu.state).accessibility_label(label));
        let apply = pending_apply_button("apply-profile", "Apply profile", request, window, cx);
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
            .children(write_line(Setting::Xmp, cx))
            .into_any_element()
    }
}

fn muted(text: &'static str, cx: &Context<Page>) -> AnyElement {
    div()
        .text_size(TYPE_LABEL)
        .text_color(cx.theme().muted_foreground)
        .child(text)
        .into_any_element()
}
