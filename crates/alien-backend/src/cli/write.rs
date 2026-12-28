//! Writes through `alienfan-cli`, one command per process.

use std::sync::{MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use alien_core::{Capabilities, Machine, ThermalSnapshot};

use super::{CliBackend, fan_output, read};
use crate::BackendError;
use crate::control::{Action, Command, PlanBoost, PlanWrite, ThermalWriter, Written};

/// How long to wait for a killed process to let go before giving up.
const BUSY_WAIT: Duration = Duration::from_secs(10);
const BUSY_RETRY: Duration = Duration::from_millis(50);
/// The fan loop would rather miss a reading than wait long for one.
const LOOP_BUSY_WAIT: Duration = Duration::from_secs(1);

impl ThermalWriter for CliBackend {
    fn write(&self, command: &Command) -> Result<Written, BackendError> {
        self.write_unless(command, &|| false)
    }

    fn write_unless(
        &self,
        command: &Command,
        hurried: &dyn Fn() -> bool,
    ) -> Result<Written, BackendError> {
        let mut cached = self.wait_for_fans();
        let capabilities = self.cached_probe(&mut cached, BUSY_WAIT)?;
        if hurried() {
            return Err(BackendError::Busy);
        }
        let argument = argument(&command.0);
        let sent = patiently(BUSY_WAIT, || {
            read(&*self.run_fan, &self.fan_cli, &[&argument])
        });
        // The tool never started, so there is nothing to read back.
        if let Err(
            error @ (BackendError::NotAdministrator
            | BackendError::Unavailable
            | BackendError::Busy),
        ) = sent
        {
            return Err(error);
        }
        let sent = sent.and_then(|text| fan_output::parse_write(&text));
        let after = if hurried() {
            Err(BackendError::Busy)
        } else {
            let after = patiently(BUSY_WAIT, || self.snapshot(capabilities));
            // A failed read forces a new probe.
            *cached = after.is_ok().then_some(capabilities);
            after
        };
        Ok(Written { sent, after })
    }

    fn plan_boost(&self, plan: Option<&str>) -> Result<PlanBoost, BackendError> {
        self.power_cfg.read(plan)
    }

    fn write_plan(&self, write: &PlanWrite) -> Result<(), BackendError> {
        self.power_cfg.write(&write.0)
    }

    fn write_at_once(&self, command: &Command) -> Result<Written, BackendError> {
        {
            let mut cached = self.wait_for_fans();
            if cached.is_none() {
                *cached = *self.known.lock().unwrap_or_else(PoisonError::into_inner);
            }
        }
        self.write(command)
    }

    fn settled_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        self.snapshot_within(BUSY_WAIT, &|| false)
    }

    fn loop_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        self.snapshot_within(LOOP_BUSY_WAIT, &|| false)
    }

    fn loop_snapshot_unless(
        &self,
        hurried: &dyn Fn() -> bool,
    ) -> Result<ThermalSnapshot, BackendError> {
        self.snapshot_within(LOOP_BUSY_WAIT, hurried)
    }

    /// A new probe and the state read, each after a full busy wait.
    fn max_read_time(&self) -> Duration {
        LOOP_BUSY_WAIT
            .saturating_add(BUSY_RETRY)
            .saturating_add(self.process_timeout)
            .saturating_mul(2)
    }

    fn machine(&self) -> Option<Machine> {
        Some(Machine {
            model: (self.system_model)()?,
            bios: (self.bios_version)()?,
        })
    }

    fn g_mode_return_index(&self) -> u8 {
        (self.stored_power_stage)()
    }
}

impl CliBackend {
    fn snapshot_within(
        &self,
        busy_wait: Duration,
        hurried: &dyn Fn() -> bool,
    ) -> Result<ThermalSnapshot, BackendError> {
        let mut cached = self.wait_for_fans();
        let capabilities = self.cached_probe(&mut cached, busy_wait)?;
        if hurried() {
            return Err(BackendError::Busy);
        }
        patiently(busy_wait, || self.snapshot(capabilities))
    }

    fn wait_for_fans(&self) -> MutexGuard<'_, Option<Capabilities>> {
        self.fans.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// No command is sent to hardware the probe does not support: several of
    /// them crash the tool there.
    fn cached_probe(
        &self,
        cached: &mut Option<Capabilities>,
        busy_wait: Duration,
    ) -> Result<Capabilities, BackendError> {
        let capabilities = match *cached {
            Some(capabilities) => capabilities,
            None => patiently(busy_wait, || self.probe())?,
        };
        if capabilities.fan_count == 0 {
            return Err(BackendError::NoFanDevice);
        }
        *cached = Some(capabilities);
        *self.known.lock().unwrap_or_else(PoisonError::into_inner) = Some(capabilities);
        Ok(capabilities)
    }
}

fn patiently<T>(
    busy_wait: Duration,
    mut attempt: impl FnMut() -> Result<T, BackendError>,
) -> Result<T, BackendError> {
    let started = Instant::now();
    loop {
        match attempt() {
            Err(BackendError::Busy) if started.elapsed() < busy_wait => thread::sleep(BUSY_RETRY),
            result => return result,
        }
    }
}

fn argument(action: &Action) -> String {
    match action {
        Action::Manual => "unlock".to_owned(),
        Action::Power(index) => format!("setpower={index}"),
        Action::GMode(on) => format!("setgmode={}", u8::from(*on)),
        Action::FanBoost(boosts) => {
            let values: Vec<String> = boosts.iter().map(u8::to_string).collect();
            format!("setfans={}", values.join(","))
        }
        Action::Tcc(celsius) => format!("settcc={celsius}"),
        Action::Xmp(profile) => format!("setxmp={}", profile.get()),
    }
}
