//! What the pages share: the latest readings and the saved configuration.
//!
//! A page reads it from [`state`], redraws with `cx.observe`, and asks for
//! things with [`send`]. No read or file access happens on the UI thread.
//!
//! ```ignore
//! let service = crate::service::state(cx);
//! cx.observe(&service, |_, _, cx| cx.notify()).detach();
//! let readings = service.read(cx).telemetry();
//! ```

mod apply_profile;
mod banner;
mod boost_record;
mod closing;
mod config;
mod control;
mod draft;
mod full_gaming;
pub(crate) mod helper;
pub mod instance;
mod lighting;
mod lights;
pub mod options;
pub(crate) mod processes;
mod save_words;
mod telemetry;
#[cfg(test)]
mod tests;
pub(crate) mod timing;

use std::sync::Arc;

use alien_backend::ReadBackend;
use alien_core::{AppSettings, CpuBoostMode, Profiles, Rgb, SavedCurve, XmpProfile};
use alien_store::Store;
use gpui_kit::{App, AppContext as _, Context, Entity, Global, Task, Window};

pub use apply_profile::{
    Forecast, NO_WAY_BACK, NOT_LEARNED, PartForecast, PartResult, ProfileApply,
};
pub use banner::{banner, has_banner};
pub(crate) use closing::close_for_real;
pub use config::ConfigState;
pub use control::{Control, CurveRefusal, LastWrite, Phase, Setting, WriteOutcome};
pub use draft::{NameDraft, renamed};
pub use full_gaming::{FULL_GAMING_CPU_NOTE, FullGaming};
pub use lighting::Lighting;
pub use lights::{
    LeftOut, LeftOutWhy, LightPhase, LightPlan, LightResult, PowerPlan, PowerResult, power_chain,
};
pub use telemetry::Telemetry;

use control::{Operation, Tuning};

/// Something a page asks for. The result shows up in [`Service`]. Every check
/// is made by the service, whoever sends the request.
#[derive(Debug)]
pub enum Request {
    /// Read now, whether or not a read is due.
    Refresh,
    /// Read the lights once. They are never polled.
    ReadLighting,
    /// Replace the settings in memory. They are saved by themselves. Ignored
    /// while loading, as is the next request.
    ChangeSettings(Box<AppSettings>),
    /// Replace the profiles in memory, which wait for
    /// [`SaveConfig`](Self::SaveConfig). Apart from the settings, so that a
    /// page with an old copy of one cannot undo a change to the other.
    ChangeProfiles(Box<Profiles>),
    /// Replace the user's own fan curves. They are saved by themselves, and
    /// nothing is applied.
    ChangeCurves(Vec<SavedCurve>),
    SaveConfig,
    /// A profile name still being typed, or `None` once it is applied or
    /// dropped. It counts as unsaved, and saving on close applies it.
    NameDraft(Option<NameDraft>),
    /// Write what the latest failed save was writing.
    RetrySave,
    /// For a file that cannot be used: keep it under another name and save
    /// the configuration in memory in its place.
    KeepOldAndStartNew,
    /// Close the message that says where the old file went.
    DismissKeptFile,
    /// Send only from the enable dialog, once the user has confirmed.
    EnableControl,
    /// Also the retry after a disable that failed, and how curves are stopped.
    DisableControl,
    /// Drop the result of the latest write, so that what shows next belongs to
    /// what is asked next.
    ForgetLastWrite,
    /// Close the message about how control ended.
    DismissControlMessage,
    /// `index` counts the power states the machine reports.
    ApplyPowerMode {
        index: usize,
    },
    /// Hold the fans on these curves, or change to them while curves run.
    ApplyCurves(Vec<SavedCurve>),
    ApplyCpuBoost {
        plugged_in: CpuBoostMode,
        on_battery: CpuBoostMode,
    },
    /// Send only from its own confirmation dialog, which names the value.
    ApplyTcc {
        celsius: u8,
    },
    /// Send only from its own confirmation dialog, which names the profile.
    ApplyXmp {
        profile: XmpProfile,
    },
    /// Read the CPU boost mode. It is never polled.
    ReadCpuBoost,
    /// Use the profile of this name, as it is in memory.
    ApplyProfile {
        name: String,
    },
    /// G-Mode on and CPU boost Aggressive while plugged in.
    ApplyFullGaming,
    /// Put back the boost mode an earlier run changed and never restored.
    RestoreCpuBoost,
    /// Send only once the user has confirmed that the lights may be changed.
    /// Reads, and writes nothing. Holds until control is turned off, the
    /// computer sleeps or the app ends.
    EnableLightWrites,
    /// One colour on every light that can be changed. `brightness` is in
    /// percent, and 0 means off. Ignored until confirmed, and while a write
    /// runs.
    SetLights {
        colour: Rgb,
        brightness: u8,
    },
    DisableLightWrites,
    /// Send only from its own confirmation dialog, which names both colours.
    /// Saved in the laptop. `shown` is what the dialog was asked about.
    SetPowerButton {
        plugged_in: Rgb,
        on_battery: Rgb,
        shown: PowerPlan,
    },
}

pub struct Service {
    backend: Arc<dyn ReadBackend>,
    store: Option<Store>,
    telemetry: Telemetry,
    lighting: Lighting,
    lights: lights::Lights,
    control: Control,
    driver: control::Driver,
    closing: closing::Closing,
    applying: apply_profile::Applying,
    full_gaming: full_gaming::FullGamingState,
    config: ConfigState,
    window_visible: bool,
    read_while_hidden: bool,
    reading: bool,
    polling: Task<()>,
}

impl Service {
    /// What control has to say in the banner, if anything.
    pub(crate) fn control_message(&self) -> Option<String> {
        control::messages::contents(&self.control).map(|(message, _)| message)
    }
}

struct Handle(Entity<Service>);

impl Global for Handle {}

/// Call once, after [`crate::backend::init`]. Without a store nothing is
/// loaded or saved.
pub fn init(store: Option<Store>, cx: &mut App) {
    let backend = crate::backend::backend(cx);
    let writer = crate::backend::writer(cx);
    let light_writer = crate::backend::light_writer(cx);
    let processes = crate::backend::processes(cx);
    let guardian = crate::backend::take_guardian(cx);
    let lights = lights::Lights::new(light_writer, processes.clone());
    let service = cx.new(|cx| {
        let driver = control::Driver::new(writer, processes, guardian);
        Service::new(backend, driver, lights, store, cx)
    });
    cx.set_global(Handle(service.clone()));
    let sleeping = service.clone();
    cx.on_system_sleep(move |cx| {
        sleeping.update(cx, |service, cx| service.sleep(cx));
    })
    .detach();
    cx.on_app_quit(move |cx| {
        // In the closure itself: the future is given only a moment.
        service.update(cx, |service, cx| {
            service.end_now(timing::QUIT_WAIT, cx);
            service.flush();
        });
        std::future::ready(())
    })
    .detach();
}

/// Call when this is known to be the only running copy. Until then control
/// cannot be enabled.
pub fn single_copy_held(cx: &mut App) {
    state(cx).update(cx, |service, _| service.set_single_copy());
}

pub fn state(cx: &App) -> Entity<Service> {
    cx.global::<Handle>().0.clone()
}

pub fn send(request: Request, cx: &mut App) {
    state(cx).update(cx, |service, cx| service.handle(request, cx));
}

/// Readings pause while the window cannot be seen, and it does not close
/// while this app controls the fans or has unsaved edits.
pub fn watch_window(window: &mut Window, cx: &mut App) {
    let service = state(cx);
    let closing = service.clone();
    window.on_window_should_close(cx, move |window, cx| {
        !crate::tray::hide_to_icon(window, cx)
            && closing.update(cx, |service, cx| service.should_close(window, cx))
    });
    window
        .observe_window_visibility(move |visibility, _, cx| {
            let visible = visibility.is_visible();
            service.update(cx, |service, cx| service.set_window_visible(visible, cx));
        })
        .detach();
}

impl Service {
    fn new(
        backend: Arc<dyn ReadBackend>,
        driver: control::Driver,
        lights: lights::Lights,
        store: Option<Store>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut service = Self {
            backend,
            config: ConfigState::new(store.is_some()),
            store,
            telemetry: Telemetry::default(),
            lighting: Lighting::default(),
            lights,
            control: Control::default(),
            driver,
            closing: closing::Closing::default(),
            applying: apply_profile::Applying::default(),
            full_gaming: full_gaming::FullGamingState::default(),
            window_visible: true,
            read_while_hidden: false,
            reading: false,
            polling: Task::ready(()),
        };
        boost_record::keep(&service.driver, service.store.clone());
        service.load_config(cx);
        service
    }

    pub fn telemetry(&self) -> &Telemetry {
        &self.telemetry
    }

    pub fn lighting(&self) -> &Lighting {
        &self.lighting
    }

    pub fn control(&self) -> &Control {
        &self.control
    }

    pub fn config(&self) -> &ConfigState {
        &self.config
    }

    fn handle(&mut self, request: Request, cx: &mut Context<Self>) {
        self.interrupt_profile(&request);
        self.interrupt_full_gaming(&request);
        match request {
            Request::Refresh => {
                self.read(cx);
                self.reread_cpu_boost(cx);
            }
            Request::ReadLighting => self.read_lighting(cx),
            Request::ChangeSettings(settings) => self.change_settings(*settings, cx),
            Request::ChangeProfiles(profiles) => self.change_profiles(*profiles, cx),
            Request::ChangeCurves(curves) => self.change_curves(curves, cx),
            Request::SaveConfig => self.save_config(cx),
            Request::NameDraft(draft) => {
                self.config.set_name_draft(draft);
                cx.notify();
            }
            Request::RetrySave => self.retry_save(cx),
            Request::KeepOldAndStartNew => self.keep_old_and_start_new(cx),
            Request::DismissKeptFile => self.dismiss_kept_file(cx),
            Request::EnableControl => self.enable_control(cx),
            Request::DisableControl => self.push(Operation::Disable, cx),
            Request::ForgetLastWrite => {
                self.control.forget_last_write();
                self.control.forget_boost_failure();
                self.forget_profile_apply();
                self.forget_full_gaming();
                cx.notify();
            }
            Request::DismissControlMessage => {
                self.control.dismiss();
                cx.notify();
            }
            Request::ApplyPowerMode { index } => self.push(Operation::PowerMode(index), cx),
            Request::ApplyCurves(curves) => self.apply_curves(&curves, cx),
            Request::ApplyCpuBoost {
                plugged_in,
                on_battery,
            } => self.apply_cpu_boost(plugged_in, on_battery, cx),
            Request::ApplyTcc { celsius } => self.apply_tuning(Tuning::Tcc(celsius), cx),
            Request::ApplyXmp { profile } => self.apply_tuning(Tuning::Xmp(profile), cx),
            Request::ReadCpuBoost => self.read_cpu_boost(cx),
            Request::ApplyProfile { name } => self.apply_profile(name, cx),
            Request::ApplyFullGaming => self.press_full_gaming(cx),
            Request::RestoreCpuBoost => self.restore_cpu_boost(cx),
            Request::EnableLightWrites => self.enable_light_writes(cx),
            Request::SetLights { colour, brightness } => self.set_lights(colour, brightness, cx),
            Request::DisableLightWrites => self.drop_light_writes(cx),
            Request::SetPowerButton {
                plugged_in,
                on_battery,
                shown,
            } => self.set_power_button(plugged_in, on_battery, shown, cx),
        }
    }
}
