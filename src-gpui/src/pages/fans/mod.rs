//! Fans page: modes, fans, sensors, fan curves and CPU settings. Nothing is
//! written without cooling control and a confirmation.

mod all_fans;
mod apply;
#[cfg(test)]
mod choice_stuck_tests;
#[cfg(test)]
mod choice_tests;
mod choices;
#[cfg(test)]
mod control_tests;
mod draft;
#[cfg(test)]
mod first_version_tests;
mod geometry;
#[cfg(test)]
mod hover_tests;
mod maximum;
mod menu_item;
mod modes;
mod overclocking;
mod paint;
mod plot;
mod processor;
mod result;
mod saved;
mod side;
#[cfg(test)]
mod tab_tests;
mod table;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tuning_tests;
mod view;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use super::age;

use alien_backend::{BackendError, ReadBackend};
use alien_core::{Capabilities, CpuBoost, CurvePoint, ThermalSnapshot};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Bounds, Context, FocusHandle, Hsla, Pixels, ScrollHandle, Subscription, Task, Window,
};

use crate::backend::backend;
use crate::components::confirm::{Confirmation, confirm};
use crate::components::reveal::Reveal;
use crate::components::simple_choices::SimpleChoice;
use crate::service::{self, Request};
use crate::theme;
use draft::{Draft, Refusal};
use menu_item::ModeItem;
use modes::ModeMenu;
use overclocking::Overclocking;
use plot::Drag;
use processor::Menu;
use table::Column;

/// How often the page checks whether the age of its reading has to change.
const AGE_CHECK: Duration = Duration::from_secs(1);

/// One successful read.
struct Data {
    capabilities: Capabilities,
    snapshot: ThermalSnapshot,
}

pub struct Page {
    /// Only for the CPU boost mode. Readings come from the service.
    backend: Arc<dyn ReadBackend>,
    /// The last good read, kept when a later one fails.
    data: Option<Rc<Data>>,
    failure: Option<Arc<BackendError>>,
    /// How many of the service's reads the page has taken over.
    reads: u64,
    /// "12 s", set while the reading shown is old.
    age: Option<String>,
    monitoring: bool,
    /// Highest reading of each sensor since the app started, by position.
    maxima: Vec<Option<f32>>,
    _age_check: Task<()>,
    draft: Draft,
    /// Whether the saved curves are in the draft.
    restored: bool,
    /// What could not be put back, as said on the page.
    not_restored: Vec<saved::Problem>,
    /// Power state picked in the mode bar. Nothing is applied.
    chosen_state: Option<usize>,
    mode_menu: Option<ModeMenu>,
    curves_ran: bool,
    own_curves_shown: bool,
    /// A choice waiting for control to be on.
    pending: Option<SimpleChoice>,
    /// The card behind the latest write, so that its result carries its name.
    pressed: Option<SimpleChoice>,
    was_on: bool,
    /// Off while the app cannot write what the card holds.
    shows_overclocking: bool,
    /// Whether the rest of the page, under "Custom", is shown.
    custom_open: bool,
    columns: Vec<Column>,
    /// Why the last edit did nothing.
    notice: Option<Refusal>,
    plot_focus: FocusHandle,
    plot_bounds: Rc<Cell<Bounds<Pixels>>>,
    drag: Option<Drag>,
    table_scroll: ScrollHandle,
    reveal: Reveal,
    hover: Option<CurvePoint>,
    /// Plugged in and on battery. Built by the first draw with data.
    boost_menus: Option<[Menu<ModeItem>; 2]>,
    /// Read when the page opens, after a change and on Refresh, never on a
    /// poll: it starts a process. Without it the rest of the page still works.
    boost: Option<Result<CpuBoost, BackendError>>,
    control_busy: bool,
    _service_changed: Subscription,
    overclocking: Overclocking,
}

impl Page {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let service = service::state(cx);
        let service_changed = cx.observe(&service, |page: &mut Self, _, cx| page.follow(cx));
        // The service says nothing while a read hangs or monitoring is off.
        let age_check = cx.spawn(async move |page, cx| {
            loop {
                cx.background_executor().timer(AGE_CHECK).await;
                // The page is gone if the window closed.
                if page.update(cx, |page, cx| page.check_age(cx)).is_err() {
                    break;
                }
            }
        });
        let mut page = Self {
            backend: backend(cx),
            data: None,
            failure: None,
            reads: 0,
            age: None,
            monitoring: true,
            maxima: Vec::new(),
            _age_check: age_check,
            draft: Draft::default(),
            restored: false,
            not_restored: Vec::new(),
            chosen_state: None,
            mode_menu: None,
            curves_ran: false,
            own_curves_shown: false,
            pending: None,
            pressed: None,
            was_on: false,
            shows_overclocking: false,
            custom_open: false,
            columns: Vec::new(),
            notice: None,
            plot_focus: cx.focus_handle().tab_stop(true),
            plot_bounds: Rc::default(),
            drag: None,
            table_scroll: ScrollHandle::new(),
            reveal: Reveal::default(),
            hover: None,
            boost_menus: None,
            boost: None,
            control_busy: false,
            _service_changed: service_changed,
            overclocking: Overclocking::default(),
        };
        page.follow(cx);
        page.read_boost(cx);
        page
    }

    /// Takes over what the service now has.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let state = service::state(cx);
        let service = state.read(cx);
        let telemetry = service.telemetry();
        let new_read = telemetry.reads() != self.reads;
        self.reads = telemetry.reads();
        let read = telemetry.capabilities().zip(telemetry.snapshot());
        if let Some((capabilities, snapshot)) = read.filter(|_| new_read) {
            let snapshot = snapshot.clone();
            self.record_maxima(&snapshot);
            self.data = Some(Rc::new(Data {
                capabilities,
                snapshot,
            }));
        }
        self.failure = telemetry.error().cloned();
        self.monitoring = service.config().config().settings.monitoring.enabled;
        self.age = age::of_old_reading(service);
        // A mode picked before the curves started is not a wish to stop them.
        let running = service.control().curves_running();
        if running && !std::mem::replace(&mut self.curves_ran, running) {
            self.chosen_state = None;
        }
        self.curves_ran = running;
        // The page opens on the user's own curves; it can be closed again.
        let control = service.control();
        let own_curves = control.curves_confirmed() && !control.fans_at_full();
        if own_curves && !self.own_curves_shown {
            self.custom_open = true;
        }
        self.own_curves_shown = running && (self.own_curves_shown || own_curves);
        let busy = service.control().in_flight();
        // Something was just applied or put back.
        if std::mem::replace(&mut self.control_busy, busy) && !busy {
            service::send(Request::Refresh, cx);
            self.read_boost(cx);
        }
        self.forget_press_when_off(cx);
        self.apply_pending(cx);
        cx.notify();
    }

    fn check_age(&mut self, cx: &mut Context<Self>) {
        let age = age::of_old_reading(service::state(cx).read(cx));
        if age != self.age {
            self.age = age;
            cx.notify();
        }
    }

    fn read_boost(&mut self, cx: &mut Context<Self>) {
        let backend = self.backend.clone();
        let read = cx.background_spawn(async move { backend.cpu_boost() });
        cx.spawn(async move |page, cx| {
            let boost = read.await;
            // The page is gone if the window closed.
            let _ = page.update(cx, |page, cx| {
                page.boost = Some(boost);
                cx.notify();
            });
        })
        .detach();
    }

    fn record_maxima(&mut self, snapshot: &ThermalSnapshot) {
        self.maxima.resize(snapshot.temperatures.len(), None);
        for (maximum, sensor) in self.maxima.iter_mut().zip(&snapshot.temperatures) {
            *maximum = (*maximum)
                .into_iter()
                .chain(sensor.degrees())
                .reduce(f32::max);
        }
    }

    /// The boost the selected fan has now, as last read.
    fn applied_boost(&self) -> Option<u8> {
        let fan = self.data.as_ref()?.snapshot.fans.get(self.draft.fan)?;
        u8::try_from(fan.boost?.min(100)).ok()
    }

    fn temperature(&self, sensor: usize) -> Option<u8> {
        let sensor = self.data.as_ref()?.snapshot.temperatures.get(sensor)?;
        Some(sensor.degrees()?.round().clamp(0., 100.) as u8)
    }

    fn after_edit(
        &mut self,
        result: Result<(), Refusal>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.drag = None;
        self.notice = result.err();
        self.keep_curves(cx);
        self.sync_table(window, cx);
        // The first child of the table is the column of labels.
        self.table_scroll.scroll_to_item(self.draft.point + 1);
        cx.notify();
    }

    fn ask_to_discard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.draft.curve().is_none() {
            return;
        }
        let confirmation = Confirmation {
            title: "Discard curve changes".into(),
            changes: vec!["The curve goes back to how it started. Undo history is lost.".into()],
            action: "Discard changes".into(),
            destructive: true,
        };
        let page = cx.entity();
        let discard = move |window: &mut Window, cx: &mut App| {
            page.update(cx, |page, cx| {
                page.draft.discard();
                page.after_edit(Ok(()), window, cx);
            });
        };
        confirm(confirmation, discard, window, cx);
    }
}

fn series_color(sensor: usize, cx: &App) -> Hsla {
    let tokens = theme::tokens(cx);
    let series = [
        tokens.series_cpu,
        tokens.series_gpu,
        tokens.series_memory,
        tokens.series_board,
    ];
    series[sensor % series.len()]
}
