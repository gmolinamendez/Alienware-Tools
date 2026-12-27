//! Fans page: modes, fans, sensors, fan curves and CPU settings. Nothing is
//! written without cooling control and a confirmation.

mod all_fans;
mod apply;
mod draft;
mod geometry;
mod overclocking;
mod paint;
mod plot;
mod processor;
mod side;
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

use alien_backend::{BackendError, ReadBackend};
use alien_core::{Capabilities, CpuBoost, CurvePoint, ThermalSnapshot};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, Bounds, Context, FocusHandle, Hsla, Pixels, ScrollHandle, Subscription, Task, Window,
};

use crate::backend::backend;
use crate::components::confirm::{Confirmation, confirm};
use crate::components::reveal::Reveal;
use crate::theme;
use draft::{Draft, Refusal};
use overclocking::Overclocking;
use plot::Drag;
use processor::{Menu, ModeItem};
use table::Column;

const POLL_INTERVAL: Duration = Duration::from_secs(5);

/// One successful read.
struct Data {
    capabilities: Capabilities,
    snapshot: ThermalSnapshot,
}

pub struct Page {
    backend: Arc<dyn ReadBackend>,
    /// The last good read, kept when a later one fails.
    data: Option<Rc<Data>>,
    failure: Option<BackendError>,
    reading: Option<Task<()>>,
    /// Set by each draw, so a page nobody sees is not polled.
    drawn: bool,
    /// Highest reading of each sensor since the app started, by position.
    maxima: Vec<Option<f32>>,
    _polling: Task<()>,
    draft: Draft,
    /// Power state picked in the mode bar. Nothing is applied.
    chosen_state: Option<usize>,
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
    _control_changed: Subscription,
    overclocking: Overclocking,
}

impl Page {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        let backend = backend(cx);
        Self::with_backend(backend, cx)
    }

    fn with_backend(backend: Arc<dyn ReadBackend>, cx: &mut Context<Self>) -> Self {
        let polling = cx.spawn(async move |page, cx| {
            loop {
                cx.background_executor().timer(POLL_INTERVAL).await;
                // The page is gone if the window closed.
                if page.update(cx, |page, cx| page.poll(cx)).is_err() {
                    break;
                }
            }
        });
        let service = crate::service::state(cx);
        let control_changed = cx.observe(&service, |page: &mut Self, service, cx| {
            let busy = service.read(cx).control().in_flight();
            // Something was just applied or put back.
            if std::mem::replace(&mut page.control_busy, busy) && !busy {
                page.read_boost(cx);
            }
            cx.notify();
        });
        let mut page = Self {
            backend,
            data: None,
            failure: None,
            reading: None,
            drawn: false,
            maxima: Vec::new(),
            _polling: polling,
            draft: Draft::default(),
            chosen_state: None,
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
            _control_changed: control_changed,
            overclocking: Overclocking::default(),
        };
        page.read(cx);
        page.read_boost(cx);
        page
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

    pub fn has_curves(&self) -> bool {
        self.draft.in_use()
    }

    fn poll(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.drawn) {
            self.read(cx);
        }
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

    /// Reads in the background. A read already running is left to finish.
    fn read(&mut self, cx: &mut Context<Self>) {
        if self.reading.is_some() {
            return;
        }
        let backend = self.backend.clone();
        let read = cx.background_spawn(async move {
            Ok::<_, BackendError>(Data {
                capabilities: backend.capabilities()?,
                snapshot: backend.thermal_snapshot()?,
            })
        });
        self.reading = Some(cx.spawn(async move |page, cx| {
            let result = read.await;
            // The page is gone if the window closed.
            let _ = page.update(cx, |page, cx| {
                page.reading = None;
                match result {
                    Ok(data) => {
                        page.record_maxima(&data.snapshot);
                        page.data = Some(Rc::new(data));
                        page.failure = None;
                    }
                    Err(error) => page.failure = Some(error),
                }
                cx.notify();
            });
        }));
        cx.notify();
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
