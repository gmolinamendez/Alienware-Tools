//! The settings and profiles. Changed settings and fan curves are saved by
//! themselves shortly after. Changed profiles wait for
//! [`Request::SaveConfig`].
//!
//! Nothing here acts on a saved value: the file can be edited by a normal
//! program, so what it asks of Windows or the machine needs a click in the app.
//!
//! [`Request::SaveConfig`]: super::Request::SaveConfig

use super::save_words::save_problem;
use super::{NameDraft, renamed};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use alien_core::{AppConfig, AppSettings, FanSettings, Profiles, RememberedModes, SavedCurve};
use alien_store::{LoadError, Loaded, SaveError, Store};
use gpui_kit::{AppContext as _, Context, Task};

use super::{Operation, Phase, Service};

const NO_FOLDER: &str =
    "Your changes are not saved: Windows gives the app no folder to keep them in.";
const NOT_MOVED: &str = "The old settings file could not be moved. Close programs that may be using \
                         it, then try again.";
/// How long after the last change the settings are saved.
pub(super) const AUTOSAVE_DELAY: Duration = Duration::from_secs(1);

/// What a save writes. `All` covers `Settings`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Scope {
    Settings,
    All,
}

#[derive(Debug)]
pub struct ConfigState {
    config: AppConfig,
    /// What the file holds, as far as is known.
    saved: AppConfig,
    loading: bool,
    has_store: bool,
    /// Saved curves that could not be read.
    lost_curves: usize,
    load_problem: Option<Arc<LoadError>>,
    save_problem: Option<String>,
    /// What the latest failed save was writing.
    failed: Option<Scope>,
    saving: Option<Scope>,
    save_next: Option<Scope>,
    /// The name an unusable file was kept under, until the user has read it.
    kept_file: Option<String>,
    autosave: Task<()>,
    name_draft: Option<NameDraft>,
}

impl ConfigState {
    pub(super) fn new(has_store: bool) -> Self {
        Self {
            config: AppConfig::default(),
            saved: AppConfig::default(),
            loading: has_store,
            has_store,
            lost_curves: 0,
            load_problem: None,
            save_problem: (!has_store).then(|| NO_FOLDER.to_owned()),
            failed: None,
            saving: None,
            save_next: None,
            kept_file: None,
            autosave: Task::ready(()),
            name_draft: None,
        }
    }

    /// The configuration in memory. The defaults until loading has ended.
    pub fn config(&self) -> &AppConfig {
        &self.config
    }

    pub fn loading(&self) -> bool {
        self.loading
    }

    /// How many saved curves were damaged and left out when loading.
    pub fn lost_curves(&self) -> usize {
        self.lost_curves
    }

    /// Profiles differ from the file, and are lost unless saved.
    pub fn unsaved(&self) -> bool {
        self.name_draft.is_some() || self.config.profiles != self.saved.profiles
    }

    /// Anything, settings too, differs from the file.
    pub(super) fn unsaved_at_all(&self) -> bool {
        // What the app learned is not an edit of the user's.
        self.unsaved()
            || self.config.settings != self.saved.settings
            || self.config.shared_fans != self.saved.shared_fans
    }

    pub(super) fn set_name_draft(&mut self, draft: Option<NameDraft>) {
        self.name_draft = draft.filter(|draft| draft.from != draft.to);
    }

    /// Why the typed name cannot become the profile's name.
    pub(super) fn refused_name(&self) -> Option<String> {
        let draft = self.name_draft.as_ref()?;
        let changed = renamed(&self.config.profiles, &draft.from, &draft.to);
        changed.err().map(|error| error.to_string())
    }

    /// Gives the profile the typed name, once. A refused name stays typed.
    pub(super) fn apply_name_draft(&mut self) {
        let Some(draft) = &self.name_draft else {
            return;
        };
        if let Ok(profiles) = renamed(&self.config.profiles, &draft.from, &draft.to) {
            self.config.profiles = profiles;
            self.name_draft = None;
        }
    }

    /// Whether a save could work: not while loading, without a folder, or
    /// over a file that cannot be used.
    pub(super) fn can_save(&self) -> bool {
        self.has_store && !self.loading && self.load_problem.is_none()
    }

    pub(super) fn saving(&self) -> bool {
        self.saving.is_some()
    }

    #[cfg(test)]
    pub(super) fn with_unsaved_profiles() -> Self {
        let mut state = Self::new(true);
        state.loading = false;
        let changed = vec![alien_core::Profile::new("Loud")];
        if let Ok(profiles) = Profiles::new(changed, "Loud".to_owned()) {
            state.config.profiles = profiles;
        }
        state
    }

    #[cfg(test)]
    pub(super) fn set_unusable_for_test(&mut self) {
        self.load_problem = Some(Arc::new(LoadError::TooLarge));
    }

    #[cfg(test)]
    pub(super) fn set_save_problem_for_test(&mut self, problem: &str) {
        self.save_problem = Some(problem.to_owned());
    }

    /// The saved file cannot be used. It is left as it is, and saving is
    /// refused until [`KeepOldAndStartNew`](super::Request).
    pub fn load_problem(&self) -> Option<&Arc<LoadError>> {
        self.load_problem.as_ref()
    }

    /// Whether there is anywhere to save to.
    pub fn has_store(&self) -> bool {
        self.has_store
    }

    /// Whether [`KeepOldAndStartNew`](super::Request) applies: the file is at
    /// fault, not the folder it is in.
    pub fn can_keep_old(&self) -> bool {
        matches!(&self.load_problem, Some(problem) if !matches!(**problem, LoadError::Folder(_)))
    }

    /// Where the unusable file went, to be told once.
    pub fn kept_file(&self) -> Option<&str> {
        self.kept_file.as_deref()
    }

    /// Why the latest save failed. [`RetrySave`](super::Request) tries again.
    pub fn save_problem(&self) -> Option<&str> {
        self.save_problem.as_deref()
    }

    fn to_write(&self, scope: Scope) -> AppConfig {
        match scope {
            Scope::All => self.config.clone(),
            Scope::Settings => AppConfig {
                settings: self.config.settings.clone(),
                shared_fans: self.config.shared_fans.clone(),
                remembered_modes: self.config.remembered_modes.clone(),
                ..self.saved.clone()
            },
        }
    }

    /// What has been asked for, or is due, and is not yet known to be done.
    fn outstanding(&self) -> Option<Scope> {
        let changed = self.config.settings != self.saved.settings
            || self.config.shared_fans != self.saved.shared_fans
            || self.config.remembered_modes != self.saved.remembered_modes;
        let due = changed.then_some(Scope::Settings);
        due.max(self.saving).max(self.save_next)
    }
}

/// An error with what caused it.
fn describe(error: &dyn std::error::Error) -> String {
    match error.source() {
        Some(source) => format!("{error}: {}", describe(source)),
        None => error.to_string(),
    }
}

impl Service {
    /// Readings start once this is done, so that they follow the settings.
    pub(super) fn load_config(&mut self, cx: &mut Context<Self>) {
        let Some(store) = self.store.clone() else {
            self.restart_polling(cx);
            return;
        };
        let loaded = cx.background_spawn(async move { store.load_reporting() });
        cx.spawn(async move |service, cx| {
            let loaded = loaded.await;
            // Fails only if the service is gone.
            let _ = service.update(cx, |service, cx| {
                service.loaded(loaded);
                service.restart_polling(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn loaded(&mut self, loaded: Result<Option<Loaded>, LoadError>) {
        let state = &mut self.config;
        state.loading = false;
        match loaded {
            Ok(saved) => {
                state.lost_curves = saved.as_ref().map_or(0, |saved| saved.lost_curves);
                state.config = saved.map(|saved| saved.config).unwrap_or_default();
                state.saved = state.config.clone();
            }
            Err(error) => state.load_problem = Some(Arc::new(error)),
        }
    }

    pub(super) fn change_settings(&mut self, settings: AppSettings, cx: &mut Context<Self>) {
        let config = AppConfig {
            settings,
            ..self.config.config.clone()
        };
        self.change_config(config, cx);
    }

    pub(super) fn change_profiles(&mut self, profiles: Profiles, cx: &mut Context<Self>) {
        let config = AppConfig {
            profiles,
            ..self.config.config.clone()
        };
        self.change_config(config, cx);
    }

    /// The power modes beside the curves stay as they were.
    pub(super) fn change_curves(&mut self, curves: Vec<SavedCurve>, cx: &mut Context<Self>) {
        let old = &self.config.config.shared_fans;
        // Refused only for two curves in one place, which the page cannot make.
        let Ok(shared_fans) = FanSettings::new(old.power_modes(), curves) else {
            return;
        };
        let shared_fans = shared_fans.with_cooling(old.cooling());
        let config = AppConfig {
            shared_fans,
            ..self.config.config.clone()
        };
        self.change_config(config, cx);
    }

    /// Keeps what was learned about the power modes. It is saved like a
    /// setting.
    pub(super) fn remember_modes(
        &mut self,
        modes: Option<RememberedModes>,
        cx: &mut Context<Self>,
    ) {
        let Some(modes) = modes else {
            return;
        };
        let saved = self.config.config.remembered_modes.as_ref();
        // Nothing learned does not replace what another BIOS or model saved.
        let same_machine = saved.is_some_and(|s| s.fits(modes.machine(), modes.power_states()));
        if modes.codes().is_empty() && !same_machine {
            return;
        }
        let config = AppConfig {
            remembered_modes: Some(modes),
            ..self.config.config.clone()
        };
        self.change_config(config, cx);
    }

    fn change_config(&mut self, config: AppConfig, cx: &mut Context<Self>) {
        // What is loading would replace the change.
        if self.config.loading || self.config.config == config {
            return;
        }
        let autosaved = self.config.config.settings != config.settings
            || self.config.config.shared_fans != config.shared_fans
            || self.config.config.remembered_modes != config.remembered_modes;
        let monitoring_changed =
            self.config.config.settings.monitoring != config.settings.monitoring;
        self.config.config = config;
        if autosaved {
            self.schedule_autosave(cx);
        }
        if monitoring_changed {
            self.restart_polling(cx);
        }
        if monitoring_changed && !self.config.config.settings.monitoring.enabled {
            self.drop_light_writes(cx);
        }
        // Control needs monitoring, so turning it off ends control first.
        if !self.config.config.settings.monitoring.enabled
            && (self.control.phase() != Phase::Off || self.control.in_flight())
        {
            self.push(Operation::Disable, cx);
        }
        cx.notify();
    }

    /// Each change puts the save off again.
    fn schedule_autosave(&mut self, cx: &mut Context<Self>) {
        self.config.autosave = cx.spawn(async move |service, cx| {
            cx.background_executor().timer(AUTOSAVE_DELAY).await;
            // Fails only if the service is gone.
            let _ = service.update(cx, |service, cx| service.save(Scope::Settings, cx));
        });
    }

    pub(super) fn save_config(&mut self, cx: &mut Context<Self>) {
        self.save(Scope::All, cx);
    }

    /// Writes what failed to be written, and no more.
    pub(super) fn retry_save(&mut self, cx: &mut Context<Self>) {
        if let Some(scope) = self.config.failed {
            self.save(scope, cx);
        }
    }

    /// One save at a time, and the newest configuration ends up in the file.
    fn save(&mut self, scope: Scope, cx: &mut Context<Self>) {
        let Some(store) = self.store.clone() else {
            return;
        };
        let state = &mut self.config;
        // A file that cannot be used stays until the user says otherwise.
        if state.loading || state.load_problem.is_some() {
            return;
        }
        if state.saving.is_some() {
            state.save_next = state.save_next.max(Some(scope));
            return;
        }
        state.saving = Some(scope);
        let config = state.to_write(scope);
        let written = cx.background_spawn(async move {
            let saved = store.save(&config);
            (config, saved)
        });
        cx.spawn(async move |service, cx| {
            let (config, saved) = written.await;
            // Fails only if the service is gone.
            let _ = service.update(cx, |service, cx| service.saved(scope, config, saved, cx));
        })
        .detach();
    }

    fn saved(
        &mut self,
        scope: Scope,
        written: AppConfig,
        saved: Result<(), SaveError>,
        cx: &mut Context<Self>,
    ) {
        let state = &mut self.config;
        state.saving = None;
        match saved {
            Ok(()) => {
                state.saved = written;
                // Saving less than what failed leaves the failure standing.
                if state.failed.is_none_or(|failed| failed <= scope) {
                    state.failed = None;
                    state.save_problem = None;
                }
            }
            // The file has become unusable since it was loaded.
            Err(SaveError::ExistingFile(error)) => state.load_problem = Some(Arc::new(error)),
            Err(error) => {
                state.failed = state.failed.max(Some(scope));
                state.save_problem = Some(save_problem(&error).to_owned());
            }
        }
        if let Some(scope) = state.save_next.take() {
            self.save(scope, cx);
        }
        self.continue_closing(cx);
        cx.notify();
    }

    /// Writes what is still outstanding, at once. For when the app is quitting
    /// and there is no later. A failure can no longer be shown.
    pub(super) fn flush(&mut self) {
        let state = &self.config;
        if state.loading || state.load_problem.is_some() {
            return;
        }
        let Some((store, scope)) = self.store.as_ref().zip(state.outstanding()) else {
            return;
        };
        if let Err(error) = Store::save(store, &state.to_write(scope)) {
            eprintln!("Could not save on quitting: {}", describe(&error));
        }
    }

    pub(super) fn keep_old_and_start_new(&mut self, cx: &mut Context<Self>) {
        let Some(store) = self.store.clone() else {
            return;
        };
        // Only a file that cannot be used is ever moved, and only once.
        if !self.config.can_keep_old() || self.config.saving.is_some() {
            return;
        }
        self.config.saving = Some(Scope::All);
        let moved = cx.background_spawn(async move { store.set_aside() });
        cx.spawn(async move |service, cx| {
            let moved = moved.await;
            // Fails only if the service is gone.
            let _ = service.update(cx, |service, cx| service.moved_aside(moved, cx));
        })
        .detach();
    }

    pub(super) fn dismiss_kept_file(&mut self, cx: &mut Context<Self>) {
        self.config.kept_file = None;
        cx.notify();
    }

    fn moved_aside(&mut self, moved: std::io::Result<PathBuf>, cx: &mut Context<Self>) {
        self.config.saving = None;
        match moved {
            Ok(kept) => {
                let name = kept.file_name();
                self.config.kept_file = name.map(|name| name.to_string_lossy().into_owned());
                self.config.load_problem = None;
                self.config.save_problem = None;
                self.config.failed = None;
                self.save(Scope::All, cx);
            }
            Err(error) => {
                eprintln!("Could not move the settings file: {error}");
                self.config.save_problem = Some(NOT_MOVED.to_owned());
            }
        }
        cx.notify();
    }
}
