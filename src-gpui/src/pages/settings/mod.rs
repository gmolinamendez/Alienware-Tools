//! Settings page: a section list and one scrolling form. The values are test
//! data kept in memory; nothing is saved and nothing is written to hardware.

mod availability;
mod catalog;
mod draft;
mod fields;
mod rows;
#[cfg(test)]
mod tests;
mod view;

use std::sync::Arc;

use alien_backend::ReadBackend;
use gpui_kit::prelude::*;
use gpui_kit::{Context, FocusHandle, Point, Task, Window};

use self::availability::{FanSide, Hardware, LightSide};
use self::catalog::Section;
use self::draft::{Draft, Toggle};
use self::fields::Fields;
use crate::backend::backend;
use crate::components::reveal::Reveal;

pub struct Page {
    backend: Arc<dyn ReadBackend>,
    hardware: Hardware,
    draft: Draft,
    section: Section,
    reveal: Reveal,
    /// One per section, in list order.
    section_focus: [FocusHandle; Section::ALL.len()],
    fields: Fields,
    probe: Task<()>,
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
        let draft = Draft::default();
        let fields = Fields::new(&draft, window, cx);
        let mut page = Self {
            backend,
            hardware: Hardware::default(),
            draft,
            section: Section::Application,
            section_focus: Section::ALL.map(|_| cx.focus_handle()),
            reveal: Reveal::default(),
            fields,
            probe: Task::ready(()),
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
        let last = Section::ALL.len() - 1;
        let index = (self.section as usize)
            .saturating_add_signed(step)
            .min(last);
        self.section_focus[index].focus(window, cx);
        self.show(Section::ALL[index], cx);
    }

    /// A switch on a locked row changes nothing.
    fn set_toggle(&mut self, toggle: Toggle, on: bool, cx: &mut Context<Self>) {
        let locked = Section::ALL
            .iter()
            .flat_map(|section| section.rows())
            .filter(|row| row.control == catalog::Control::Switch(toggle))
            .any(|row| self.hardware.lock_reason(row.need).is_some());
        if !locked {
            *toggle.value_mut(&mut self.draft) = on;
            cx.notify();
        }
    }
}
