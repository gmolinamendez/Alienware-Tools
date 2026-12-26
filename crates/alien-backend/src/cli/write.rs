//! Writes through `alienfan-cli`, one command per process.

use std::sync::{MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use alien_core::{Capabilities, ThermalSnapshot};

use super::{CliBackend, fan_output, read};
use crate::BackendError;
use crate::control::{Action, Command, ThermalWriter, Written};

/// How long to wait for a killed process to let go before giving up.
const BUSY_WAIT: Duration = Duration::from_secs(10);
const BUSY_RETRY: Duration = Duration::from_millis(50);

impl ThermalWriter for CliBackend {
    fn write(&self, command: &Command) -> Result<Written, BackendError> {
        let mut cached = self.wait_for_fans();
        let capabilities = self.cached_probe(&mut cached)?;
        let argument = argument(&command.0);
        let sent = patiently(|| read(&*self.run_fan, &self.fan_cli, &[&argument]));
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
        let after = patiently(|| self.snapshot(capabilities));
        // A failed read forces a new probe.
        *cached = after.is_ok().then_some(capabilities);
        Ok(Written { sent, after })
    }

    fn settled_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        let mut cached = self.wait_for_fans();
        let capabilities = self.cached_probe(&mut cached)?;
        patiently(|| self.snapshot(capabilities))
    }

    fn g_mode_return_index(&self) -> u8 {
        (self.stored_power_stage)()
    }
}

impl CliBackend {
    fn wait_for_fans(&self) -> MutexGuard<'_, Option<Capabilities>> {
        self.fans.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// No command is sent to hardware the probe does not support: several of
    /// them crash the tool there.
    fn cached_probe(
        &self,
        cached: &mut Option<Capabilities>,
    ) -> Result<Capabilities, BackendError> {
        let capabilities = match *cached {
            Some(capabilities) => capabilities,
            None => patiently(|| self.probe())?,
        };
        if capabilities.fan_count == 0 {
            return Err(BackendError::NoFanDevice);
        }
        *cached = Some(capabilities);
        Ok(capabilities)
    }
}

fn patiently<T>(mut attempt: impl FnMut() -> Result<T, BackendError>) -> Result<T, BackendError> {
    let started = Instant::now();
    loop {
        match attempt() {
            Err(BackendError::Busy) if started.elapsed() < BUSY_WAIT => thread::sleep(BUSY_RETRY),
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
        Action::CpuBoost { ac, dc } => format!("setperf={},{}", ac.code(), dc.code()),
        Action::Tcc(celsius) => format!("settcc={celsius}"),
        Action::Xmp(profile) => format!("setxmp={}", profile.get()),
    }
}
