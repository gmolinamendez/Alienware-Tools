//! Access through `alienfan-cli` and `alienrgb-cli`.

mod fan_output;
mod lighting_write;
mod registry;
mod rgb_output;
#[cfg(test)]
mod tests;
mod write;

use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::time::Duration;

use alien_core::{Capabilities, CpuBoost, LightingInventory, ThermalSnapshot};
use registry::{bios_version, registry_lists_light_device, stored_power_stage, system_model};

use crate::power_cfg::PowerCfg;
use crate::{
    BackendError, ProcessError, ProcessLimits, ProcessOutput, ProcessRunner, ReadBackend,
    known_models,
};

/// Windows `ERROR_ELEVATION_REQUIRED`.
const ELEVATION_REQUIRED: i32 = 740;

// The arguments for reading. None of them writes hardware; writes are in
// `write`.
const PROBE_ARGS: [&str; 0] = [];
const SNAPSHOT_ARGS: [&str; 6] = [
    "rpm",
    "maxrpm",
    "getfans",
    "getfans=raw",
    "temp",
    "getpower",
];
const LIGHTING_ARGS: [&str; 2] = ["lowlevel", "status"];
/// The least time a run of the lighting tool gets. A power-button write can
/// block for over 10 s, and killing it interrupts a write to device storage.
const LIGHTING_TIMEOUT: Duration = Duration::from_secs(60);

pub(crate) type Run = dyn Fn(&Path, &[&str]) -> Result<ProcessOutput, ProcessError> + Send + Sync;

/// Runs the vendor tools. A read that starts while another is running is
/// refused with [`BackendError::Busy`], so polls can never overlap.
pub struct CliBackend {
    fan_cli: PathBuf,
    rgb_cli: PathBuf,
    run_fan: Box<Run>,
    run_rgb: Box<Run>,
    /// The last successful probe, so that each poll starts one process.
    pub(crate) fans: Mutex<Option<Capabilities>>,
    /// The last probe a command was let through on, kept when `fans` is
    /// cleared, for a way out of manual mode that cannot wait for a new one.
    known: Mutex<Option<Capabilities>>,
    lighting: Mutex<()>,
    registry_lists_light_device: fn() -> bool,
    /// Unknown until [`CliBackend::new`] sets it, so that tests read no registry.
    pub(crate) system_model: fn() -> Option<String>,
    /// Unknown in tests, like the model.
    pub(crate) bios_version: fn() -> Option<String>,
    /// How long one run of a tool may take.
    process_timeout: Duration,
    pub(crate) power_cfg: PowerCfg,
    pub(crate) stored_power_stage: fn() -> u8,
}

impl CliBackend {
    pub fn new(fan_cli: PathBuf, rgb_cli: PathBuf, limits: ProcessLimits) -> Self {
        let lighting_limits = ProcessLimits {
            timeout: limits.timeout.max(LIGHTING_TIMEOUT),
            ..limits
        };
        let mut backend = Self::with_runners(
            fan_cli,
            rgb_cli,
            runner(limits),
            runner(lighting_limits),
            registry_lists_light_device,
            PowerCfg::system(),
        );
        backend.process_timeout = limits.timeout;
        backend.system_model = system_model;
        backend.bios_version = bios_version;
        backend
    }

    pub(crate) fn with_runners(
        fan_cli: PathBuf,
        rgb_cli: PathBuf,
        run_fan: Box<Run>,
        run_rgb: Box<Run>,
        registry_lists_light_device: fn() -> bool,
        power_cfg: PowerCfg,
    ) -> Self {
        Self {
            fan_cli,
            rgb_cli,
            run_fan,
            run_rgb,
            fans: Mutex::new(None),
            known: Mutex::new(None),
            lighting: Mutex::new(()),
            registry_lists_light_device,
            system_model: || None,
            bios_version: || None,
            process_timeout: Duration::ZERO,
            power_cfg,
            stored_power_stage,
        }
    }

    /// What the status read reports, completed for a known model. The page and
    /// the check before a write both take it from here.
    fn inventory(&self, status: &str) -> Result<LightingInventory, BackendError> {
        let mut inventory = rgb_output::parse_status(status)?;
        known_models::complete((self.system_model)().as_deref(), &mut inventory);
        Ok(inventory)
    }

    /// Without arguments the fan tool only probes and prints its usage. It
    /// still creates its own registry keys if they are missing.
    fn probe(&self) -> Result<Capabilities, BackendError> {
        let text = read(&*self.run_fan, &self.fan_cli, &PROBE_ARGS)?;
        fan_output::parse_probe(&text)
    }

    fn snapshot(&self, capabilities: Capabilities) -> Result<ThermalSnapshot, BackendError> {
        let mut args = SNAPSHOT_ARGS.to_vec();
        args.push("gmode");
        if capabilities.tcc {
            args.push("gettcc");
        }
        if capabilities.xmp {
            args.push("getxmp");
        }
        let text = read(&*self.run_fan, &self.fan_cli, &args)?;
        fan_output::parse_snapshot(&text)
    }
}

impl ReadBackend for CliBackend {
    fn cpu_boost(&self) -> Result<CpuBoost, BackendError> {
        Ok(self.power_cfg.read(None)?.boost)
    }

    fn capabilities(&self) -> Result<Capabilities, BackendError> {
        let mut cached = lock(&self.fans)?;
        *cached = None;
        let capabilities = self.probe()?;
        *cached = Some(capabilities);
        Ok(capabilities)
    }

    fn thermal_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        let mut cached = lock(&self.fans)?;
        // Taken out first, so that any failure forces a new probe.
        let capabilities = match cached.take() {
            Some(capabilities) => capabilities,
            None => self.probe()?,
        };
        if capabilities.fan_count == 0 {
            return Err(BackendError::NoFanDevice);
        }
        let snapshot = self.snapshot(capabilities)?;
        *cached = Some(capabilities);
        Ok(snapshot)
    }

    fn lighting_inventory(&self) -> Result<LightingInventory, BackendError> {
        let _running = lock(&self.lighting)?;
        // Without a listed device, `status` falls through to the LightFX
        // path, which writes.
        if !(self.registry_lists_light_device)() {
            return Err(BackendError::LightingUnavailable);
        }
        let text = read(&*self.run_rgb, &self.rgb_cli, &LIGHTING_ARGS)?;
        self.inventory(&text)
    }
}

fn runner(limits: ProcessLimits) -> Box<Run> {
    run_with(ProcessRunner::new(limits))
}

pub(crate) fn run_with(runner: ProcessRunner) -> Box<Run> {
    Box::new(move |program, args| {
        let args: Vec<&OsStr> = args.iter().map(OsStr::new).collect();
        runner.run(program, &args)
    })
}

fn lock<T>(mutex: &Mutex<T>) -> Result<MutexGuard<'_, T>, BackendError> {
    match mutex.try_lock() {
        Ok(guard) => Ok(guard),
        Err(TryLockError::WouldBlock) => Err(BackendError::Busy),
        // The guarded values stay valid if a holder panicked.
        Err(TryLockError::Poisoned(poisoned)) => Ok(poisoned.into_inner()),
    }
}

fn read(run: &Run, program: &Path, args: &[&str]) -> Result<String, BackendError> {
    let output = run(program, args).map_err(backend_error)?;
    // The tools exit with 0 even on failure, so anything else is a crash.
    if output.exit_code != Some(0) {
        return Err(BackendError::Crashed {
            exit_code: output.exit_code,
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub(crate) fn backend_error(error: ProcessError) -> BackendError {
    match &error {
        ProcessError::Spawn { source, .. } if source.raw_os_error() == Some(ELEVATION_REQUIRED) => {
            BackendError::NotAdministrator
        }
        ProcessError::Spawn { source, .. } if source.kind() == io::ErrorKind::NotFound => {
            BackendError::Unavailable
        }
        ProcessError::StillRunning => BackendError::Busy,
        _ => BackendError::Process(error),
    }
}
