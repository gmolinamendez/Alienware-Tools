//! Overview page: temperature and fan tiles, the four choices with the mode the
//! computer is in, temperature history, and the cooling and lighting summaries.
//! Only a confirmed choice writes anything.

mod cards;
mod chart;
mod data;
mod sensors;
#[cfg(test)]
mod tests;
mod view;

use std::time::{Duration, Instant};

use alien_core::LightingInventory;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Subscription, Task, Window};

use self::data::{History, Problem, Thermal};
use super::age;
use crate::choice_panel::{ChoicePanel, Custom};
use crate::components::reveal::Reveal;
use crate::service::{self, Request};

/// How often the page checks whether the age of its reading has to change.
const AGE_CHECK: Duration = Duration::from_secs(1);
/// Readings do not arrive to the millisecond.
const SAMPLE_SLACK: Duration = Duration::from_millis(500);

/// Whether a new reading goes into the history. While curves run one arrives
/// every second, and the history keeps to one per monitoring interval.
fn sample_due(since_last: Option<Duration>, interval: Duration, curves_running: bool) -> bool {
    !curves_running || since_last.is_none_or(|since| since + SAMPLE_SLACK >= interval)
}

pub struct Page {
    /// `None` until the first read returns.
    thermal: Option<Result<Thermal, Problem>>,
    lighting: Option<Result<LightingInventory, Problem>>,
    history: History,
    /// How many of the service's reads are in the history.
    reads: u64,
    sampled_at: Option<Instant>,
    /// Why the latest read failed, also when an earlier one worked.
    problem: Option<Problem>,
    /// "12 s", set while the reading shown is old.
    age: Option<String>,
    monitoring: bool,
    reveal: Reveal,
    /// Whether the list of all sensors is open, kept while the app runs.
    sensors_open: bool,
    choices: Entity<ChoicePanel>,
    _age_check: Task<()>,
    _service: Subscription,
}

impl Page {
    pub fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let service = service::state(cx);
        let changed = cx.observe(&service, |page, _, cx| page.follow(cx));
        // The service says nothing while a read hangs or monitoring is off.
        let age_check = cx.spawn(async move |page, cx| {
            loop {
                cx.background_executor().timer(AGE_CHECK).await;
                let checked = page.update(cx, |page, cx| page.check_age(cx));
                if checked.is_err() {
                    break;
                }
            }
        });
        let mut page = Self {
            thermal: None,
            lighting: None,
            history: History::default(),
            reads: 0,
            sampled_at: None,
            problem: None,
            age: None,
            monitoring: true,
            reveal: Reveal::default(),
            sensors_open: false,
            choices: cx.new(|cx| ChoicePanel::new(Custom::OnFans, cx)),
            _age_check: age_check,
            _service: changed,
        };
        // Lights are read only when a page asks.
        let lights = service.read(cx).lighting();
        if lights.inventory().is_none() && !lights.loading() {
            service::send(Request::ReadLighting, cx);
        }
        page.follow(cx);
        page
    }

    /// Takes over what the service now has. A sample is added to the history
    /// only for a new read, a gap for a failed one.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let state = service::state(cx);
        let service = state.read(cx);
        let telemetry = service.telemetry();
        if telemetry.reads() != self.reads {
            self.reads = telemetry.reads();
            let since_last = self.sampled_at.map(|at| at.elapsed());
            let running = service.control().curves_running();
            if sample_due(since_last, service.reading_interval(), running) {
                let fresh = telemetry.snapshot().filter(|_| telemetry.error().is_none());
                self.history.record(fresh);
                self.sampled_at = Some(Instant::now());
            }
        }
        self.thermal = data::thermal(telemetry);
        self.problem = telemetry.error().map(|error| Problem::from(&**error));
        self.lighting = data::lighting(service.lighting());
        self.monitoring = service.config().config().settings.monitoring.enabled;
        self.age = age::of_old_reading(service);
        cx.notify();
    }

    fn check_age(&mut self, cx: &mut Context<Self>) {
        let age = age::of_old_reading(service::state(cx).read(cx));
        if age != self.age {
            self.age = age;
            cx.notify();
        }
    }
}
