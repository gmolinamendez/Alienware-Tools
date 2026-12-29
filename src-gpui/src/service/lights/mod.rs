//! Changing the lights. Nothing is written unless the user confirmed it since
//! the app started, and never because of a saved value.

mod plan;
mod power_button;

use std::sync::Arc;

use alien_backend::{LightWriteError, LightingControl, LightingPermit, LightingWriter};
use alien_core::{LightWrite, LightingInventory, Rgb};
use gpui_kit::{AppContext as _, Context};

pub use plan::{LeftOut, LeftOutWhy, LightPlan};
pub use power_button::{PowerPlan, PowerResult, power_chain};

use super::Service;
use super::control::other_apps::light_refusal;
use super::processes::Processes;

const OTHER_COPY: &str = "another copy of the app may be running";
const NO_WRITER: &str = "this run of the app cannot change lights";
const CHANGED: &str = "the lights changed, look again and confirm once more";

/// How the latest confirmation or write ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LightResult {
    /// The tool finished. Whether a light changed cannot be read.
    Sent { dell_software_loaded: bool },
    /// Nothing reached the lights, for this reason.
    NotSent(String),
    /// Some lights may have changed. The text is the tool's error.
    Failed(String),
}

impl LightResult {
    /// The words for the user.
    pub fn message(&self) -> String {
        match self {
            Self::Sent {
                dell_software_loaded: false,
            } => "Sent. Look at your lights to check.".to_owned(),
            Self::Sent { .. } => "Sent. Look at your lights to check. Dell's lighting software \
                                  is loaded, so the change may not show."
                .to_owned(),
            Self::NotSent(why) => format!("Nothing was sent: {why}."),
            Self::Failed(_) => "This failed. Some lights may have changed.".to_owned(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LightPhase {
    /// Not confirmed.
    Off,
    /// Confirmed, and the lights are being read.
    Enabling,
    On,
}

/// What one confirmation gave.
struct Confirmed {
    permit: LightingPermit,
    /// The devices a write is checked against.
    chosen: LightingInventory,
}

/// A confirmation. A new one gets a new control, so that stopping the old one
/// stops only what it asked for.
struct Session {
    control: Arc<LightingControl>,
    /// What the question was asked about.
    shown: Option<LightPlan>,
    confirmed: Option<Arc<Confirmed>>,
}

pub(super) struct Lights {
    writer: Option<Arc<dyn LightingWriter>>,
    processes: Processes,
    session: Option<Session>,
    /// Stays set for a write that outlasts its confirmation.
    writing: bool,
    result: Option<LightResult>,
    power: power_button::PowerButton,
}

impl Lights {
    pub(super) fn new(writer: Option<Arc<dyn LightingWriter>>, processes: Processes) -> Self {
        Self {
            writer,
            processes,
            session: None,
            writing: false,
            result: None,
            power: power_button::PowerButton::default(),
        }
    }
}

impl Service {
    pub fn light_phase(&self) -> LightPhase {
        match &self.lights.session {
            None => LightPhase::Off,
            Some(Session {
                confirmed: None, ..
            }) => LightPhase::Enabling,
            Some(_) => LightPhase::On,
        }
    }

    pub fn light_writing(&self) -> bool {
        self.lights.writing
    }

    pub fn light_result(&self) -> Option<&LightResult> {
        self.lights.result.as_ref()
    }

    /// From the confirmed lights, or else from the latest read. `None` before
    /// either. A run that cannot write lights says only that.
    pub fn light_plan(&self) -> Option<LightPlan> {
        if self.lights.writer.is_none() {
            return Some(LightPlan::refused(NO_WRITER));
        }
        let session = self.lights.session.as_ref();
        let confirmed = session.and_then(|session| session.confirmed.as_deref());
        let chosen = confirmed.map(|confirmed| &confirmed.chosen);
        chosen.or_else(|| self.lighting.inventory()).map(plan::plan)
    }

    pub(super) fn enable_light_writes(&mut self, cx: &mut Context<Self>) {
        let Some(writer) = self.lights.writer.clone() else {
            return;
        };
        if self.lights.session.is_some() || self.power_saving() {
            return;
        }
        if !self.is_single_copy() {
            self.lights.result = Some(LightResult::NotSent(OTHER_COPY.to_owned()));
            cx.notify();
            return;
        }
        let control = Arc::new(LightingControl::new(writer));
        let shown = self.lighting.inventory().map(plan::plan);
        self.lights.session = Some(Session {
            control: control.clone(),
            shown,
            confirmed: None,
        });
        self.lights.result = None;
        cx.notify();
        let processes = self.lights.processes.clone();
        let asked = control.clone();
        let reading = cx.background_spawn(async move { confirm(&asked, &processes) });
        cx.spawn(async move |service, cx| {
            let read = reading.await;
            // Fails only if the service is gone.
            let _ = service.update(cx, |service, cx| service.confirmed(&control, read, cx));
        })
        .detach();
    }

    fn confirmed(
        &mut self,
        control: &Arc<LightingControl>,
        read: Result<Confirmed, LightResult>,
        cx: &mut Context<Self>,
    ) {
        // Dropped while the lights were read.
        let current = self.lights.session.as_mut();
        let Some(session) = current.filter(|s| Arc::ptr_eq(&s.control, control)) else {
            return;
        };
        match read {
            // What the user agreed to counts, not what is there now.
            Ok(confirmed) if session.shown == Some(plan::plan(&confirmed.chosen)) => {
                session.confirmed = Some(Arc::new(confirmed));
            }
            Ok(confirmed) => {
                self.lighting.replace(confirmed.chosen);
                self.lights.session = None;
                self.lights.result = Some(LightResult::NotSent(CHANGED.to_owned()));
            }
            Err(result) => {
                self.lights.session = None;
                self.lights.result = Some(result);
            }
        }
        cx.notify();
    }

    pub(super) fn set_lights(&mut self, colour: Rgb, brightness: u8, cx: &mut Context<Self>) {
        let Some(session) = &self.lights.session else {
            return;
        };
        let Some(confirmed) = session.confirmed.clone() else {
            return;
        };
        if self.lights.writing {
            return;
        }
        self.lights.writing = true;
        self.lights.result = None;
        cx.notify();
        let control = session.control.clone();
        let processes = self.lights.processes.clone();
        let colour = plan::dimmed(colour, brightness);
        let asked = control.clone();
        let writing = cx.background_spawn(async move {
            if let Some(why) = light_refusal(&processes()) {
                return (LightResult::NotSent(why.to_owned()), false);
            }
            write(&asked, &confirmed, colour)
        });
        cx.spawn(async move |service, cx| {
            let (result, stale) = writing.await;
            // Fails only if the service is gone.
            let _ = service.update(cx, |service, cx| {
                service.written(&control, result, stale, cx);
            });
        })
        .detach();
    }

    /// A confirmation whose lights no longer fit is dropped, so that the
    /// next one reads them again.
    fn written(
        &mut self,
        control: &Arc<LightingControl>,
        result: LightResult,
        stale: bool,
        cx: &mut Context<Self>,
    ) {
        self.lights.writing = false;
        self.lights.result = Some(result);
        let current = self.lights.session.as_ref();
        if stale && current.is_some_and(|s| Arc::ptr_eq(&s.control, control)) {
            self.drop_light_writes(cx);
        }
        cx.notify();
    }

    /// Forgets the confirmation. A write already running in the tool finishes;
    /// one that has not started is dropped. Never blocks.
    pub(super) fn drop_light_writes(&mut self, cx: &mut Context<Self>) {
        if let Some(saving) = &self.lights.power.saving {
            saving.stop();
        }
        if let Some(session) = self.lights.session.take() {
            session.control.stop();
            cx.notify();
        }
    }
}

/// Reads, and writes nothing.
fn confirm(control: &LightingControl, processes: &Processes) -> Result<Confirmed, LightResult> {
    if let Some(why) = light_refusal(&processes()) {
        return Err(LightResult::NotSent(why.to_owned()));
    }
    let (permit, chosen) = control.enable().map_err(result_of)?;
    Ok(Confirmed { permit, chosen })
}

/// The result, and whether the confirmed lights no longer fit.
fn write(control: &LightingControl, confirmed: &Confirmed, colour: Rgb) -> (LightResult, bool) {
    let plan = plan::plan(&confirmed.chosen);
    if let Some(why) = plan.refusal() {
        return (LightResult::NotSent(why.to_owned()), true);
    }
    let write = plan::steady(colour)
        .and_then(|chain| LightWrite::automatic(&confirmed.chosen, &plan.lights, chain));
    let sent = write
        .map_err(LightWriteError::Guard)
        .and_then(|write| control.apply(&confirmed.permit, &confirmed.chosen, write));
    match sent {
        Ok(sent) => {
            let dell_software_loaded = sent.dell_software_loaded;
            (
                LightResult::Sent {
                    dell_software_loaded,
                },
                false,
            )
        }
        Err(error) => {
            let stale = matches!(error, LightWriteError::Refused(_));
            (result_of(error), stale)
        }
    }
}

fn result_of(error: LightWriteError) -> LightResult {
    match error {
        LightWriteError::Off => LightResult::NotSent("the light change was stopped".to_owned()),
        LightWriteError::Refused(why) => LightResult::NotSent(why.to_owned()),
        LightWriteError::Guard(error) => LightResult::NotSent(error.to_string()),
        LightWriteError::NotSent(error) => LightResult::NotSent(error.to_string()),
        LightWriteError::Failed(error) => LightResult::Failed(error.to_string()),
    }
}
