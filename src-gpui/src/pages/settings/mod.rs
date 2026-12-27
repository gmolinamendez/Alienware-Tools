//! Settings page: a section list and one scrolling form. It shows the saved
//! settings and asks the service to change them; nothing here is written to
//! hardware.

mod availability;
mod catalog;
mod fields;
mod rows;
#[cfg(test)]
mod tests;
mod values;
mod view;

use std::sync::Arc;

use alien_backend::ReadBackend;
use alien_core::AppSettings;
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, FocusHandle, Point, Subscription, Task, Window};

use self::availability::{FanSide, Hardware, LightSide};
use self::catalog::Section;
use self::fields::Fields;
use self::values::Toggle;
use crate::backend::backend;
use crate::components::reveal::Reveal;
use crate::service::{self, Request};

const LOADING: &str = "Loading settings…";
const UNUSABLE: &str = "The settings file cannot be used, so nothing can be changed here.";

pub struct Page {
    backend: Arc<dyn ReadBackend>,
    hardware: Hardware,
    section: Section,
    /// The rarely needed rows are closed at first.
    advanced_open: bool,
    reveal: Reveal,
    /// One per section, in `Section::ALL` order.
    section_focus: [FocusHandle; Section::ALL.len()],
    fields: Fields,
    /// What the number inputs and selects were last filled with.
    filled: AppSettings,
    probe: Task<()>,
    _service: Subscription,
}

impl Page {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_backend(backend(cx), window, cx)
    }

    fn with_backend(
        backend: Arc<dyn ReadBackend>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = settings(cx).clone();
        let fields = Fields::new(&settings, window, cx);
        let changed = cx.observe_in(&service::state(cx), window, |page, _, window, cx| {
            page.fill_fields(window, cx)
        });
        let mut page = Self {
            backend,
            hardware: Hardware::default(),
            section: Section::listed().next().unwrap_or(Section::About),
            advanced_open: false,
            section_focus: Section::ALL.map(|_| cx.focus_handle()),
            reveal: Reveal::default(),
            fields,
            filled: settings,
            probe: Task::ready(()),
            _service: changed,
        };
        page.check_hardware(cx);
        page
    }

    /// Reads what the machine has, off the UI thread.
    fn check_hardware(&mut self, cx: &mut Context<Self>) {
        self.hardware = Hardware::default();
        let backend = self.backend.clone();
        let read = cx.background_spawn(async move {
            Hardware {
                fans: FanSide::from_probe(backend.capabilities()),
                lights: LightSide::from_probe(backend.lighting_inventory()),
            }
        });
        self.probe = cx.spawn(async move |page, cx| {
            let hardware = read.await;
            // The page is gone when the window has closed.
            let _ = page.update(cx, |page, cx| {
                page.hardware = hardware;
                cx.notify();
            });
        });
        cx.notify();
    }

    fn show(&mut self, section: Section, cx: &mut Context<Self>) {
        self.section = section;
        // Another section starts at its top.
        self.reveal.scroll.set_offset(Point::default());
        cx.notify();
    }

    /// Moves `step` sections up or down the list and takes the focus along.
    fn step_section(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let listed: Vec<_> = Section::listed().collect();
        let now = listed.iter().position(|&section| section == self.section);
        let index = now
            .unwrap_or_default()
            .saturating_add_signed(step)
            .min(listed.len().saturating_sub(1));
        if let Some(&section) = listed.get(index) {
            self.section_focus[section as usize].focus(window, cx);
            self.show(section, cx);
        }
    }

    /// Asks the service for the settings with one thing changed. Refused while
    /// loading, and for a file that cannot be used.
    fn change(&mut self, edit: impl FnOnce(&mut AppSettings), cx: &mut Context<Self>) {
        if unavailable(cx).is_some() {
            return;
        }
        let mut changed = settings(cx).clone();
        edit(&mut changed);
        service::send(Request::ChangeSettings(Box::new(changed)), cx);
    }

    /// A switch on a locked row changes nothing.
    fn set_toggle(&mut self, toggle: Toggle, on: bool, cx: &mut Context<Self>) {
        let locked = Section::ALL
            .iter()
            .flat_map(|section| section.rows())
            .filter(|row| row.control == catalog::Control::Switch(toggle))
            .any(|row| self.hardware.lock_reason(row.need).is_some());
        if !locked {
            self.change(|settings| toggle.set(settings, on), cx);
        }
    }
}

/// The saved settings; the defaults until they are loaded.
fn settings(cx: &App) -> &AppSettings {
    &service::state(cx).read(cx).config().config().settings
}

/// Why nothing can be changed, if so.
fn unavailable(cx: &App) -> Option<&'static str> {
    let state = service::state(cx);
    let config = state.read(cx).config();
    if config.loading() {
        Some(LOADING)
    } else {
        config.load_problem().map(|_| UNUSABLE)
    }
}
