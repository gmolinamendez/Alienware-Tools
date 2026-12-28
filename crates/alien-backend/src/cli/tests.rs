//! Fixtures are the reconstructed outputs in section 7 of
//! `docs/architecture/backend-contract.md`, with the percent lines removed.

use std::sync::{Arc, Mutex};

use alien_core::{Capabilities, FanRole, Rpm};

use super::*;
use crate::control::{LightingWriter, ThermalWriter};
use crate::power_cfg::PowerCfg;

const PROBE: &str = "AlienFan-CLI v10.2.0
Supported hardware (2933) detected, 2 fans, 5 sensors, 4 power states, G-Mode, TCC, XMP.

Usage: alienfan-cli command[=value{,value}] {command...}
";

const SNAPSHOT: &str = "AlienFan-CLI v10.2.0
Supported hardware (2933) detected, 2 fans, 5 sensors, 4 power states, G-Mode, TCC, XMP.
Fan CPU 0 RPM: 2400
Fan GPU 1 RPM: 2100
Fan CPU 0 Max. RPM: 5200
Fan GPU 1 Max. RPM: 5000
Fan CPU 0 boost: 0
Fan GPU 1 boost: 0
Fan CPU 0 boost: 0
Fan GPU 1 boost: 0
CPU Internal Thermistor: 54
GPU Internal Thermistor: 49
Motherboard Thermistor: 43
ESIF sensor 0: 55
SSD sensor 0: 38
Power mode: Level 160 (a0)
G-mode is Off
Current TCC is 100 (max 100)
Current XMP profile is 0";

const RGB_STATUS: &str = "alienrgb-cli v10.2.1
Dell API not found, 2 low-level devices found.
USB Device selected
Device #0 - Tron Lights, VID#6268, PID#1360, APIv4, 2 lights
  Light ID#0 - Rear Ring
  Light ID#2 - Power Button (Power button)
Device #1 - Mouse, with, commas, VID#1121, PID#20160, Inactive, 1 lights (inactive)
  Light ID#1 - Logo (Indicator)
1 zones:
  Zone #1 (2 lights) - Chassis Rear
Done.";

/// A stand-in that starts nothing.
fn no_power_cfg() -> PowerCfg {
    PowerCfg::new(None, Box::new(|_, _| Err(ProcessError::StillRunning)))
}

type Calls = Arc<Mutex<Vec<Vec<String>>>>;

/// A runner that answers from a script and records the arguments.
fn scripted(exit_code: i32, probe: &'static str, snapshot: &'static str) -> (Box<Run>, Calls) {
    let calls = Calls::default();
    let recorded = Arc::clone(&calls);
    let run = move |_: &Path, args: &[&str]| {
        if let Ok(mut calls) = recorded.lock() {
            calls.push(args.iter().map(ToString::to_string).collect());
        }
        let text = if args.is_empty() { probe } else { snapshot };
        Ok(ProcessOutput {
            exit_code: Some(if args.is_empty() { 0 } else { exit_code }),
            stdout: text.replace('\n', "\r\n").into_bytes(),
            stderr: Vec::new(),
        })
    };
    (Box::new(run), calls)
}

fn backend(run_fan: Box<Run>, run_rgb: Box<Run>, listed: fn() -> bool) -> CliBackend {
    CliBackend::with_runners(
        "fan".into(),
        "rgb".into(),
        run_fan,
        run_rgb,
        listed,
        no_power_cfg(),
    )
}

fn fan_backend(exit_code: i32, probe: &'static str, snapshot: &'static str) -> (CliBackend, Calls) {
    let (run_fan, calls) = scripted(exit_code, probe, snapshot);
    let (run_rgb, _) = scripted(0, "", "");
    (backend(run_fan, run_rgb, || false), calls)
}

fn calls_of(calls: &Calls) -> Vec<Vec<String>> {
    calls.lock().map(|calls| calls.clone()).unwrap_or_default()
}

#[test]
fn reads_the_contract_snapshot_and_probes_only_once() -> Result<(), BackendError> {
    let (backend, calls) = fan_backend(0, PROBE, SNAPSHOT);

    let snapshot = backend.thermal_snapshot()?;
    backend.thermal_snapshot()?;

    let gpu = snapshot.fans.get(1).ok_or(BackendError::Unavailable)?;
    assert_eq!((gpu.role, gpu.rpm), (FanRole::Gpu, Some(Rpm::new(2100))));
    assert_eq!(gpu.percent_of_max(), Some(42));
    assert_eq!(snapshot.temperatures.len(), 5);
    assert_eq!(snapshot.power_mode.map(|mode| mode.raw), Some(0xa0));
    assert_eq!(snapshot.g_mode, Some(false));
    assert_eq!(snapshot.tcc.map(|tcc| tcc.current), Some(100));
    assert_eq!(snapshot.xmp_profile, Some(0));

    let calls = calls_of(&calls);
    assert_eq!(calls.len(), 3);
    assert!(calls.first().is_some_and(Vec::is_empty));
    assert_eq!(
        calls.get(1).map(|args| args.join(" ")).as_deref(),
        Some("rpm maxrpm getfans getfans=raw temp getpower gmode gettcc getxmp")
    );
    Ok(())
}

#[test]
fn treats_failed_reads_as_missing_values() -> Result<(), BackendError> {
    let text = "Supported hardware (-1) detected, 1 fans, 1 sensors, 1 power states, G-Mode, TCC.
Fan 0 RPM: -1
Fan 0 Max. RPM: 0
Fan 0 boost: -1
Fan 0 boost: -1
Room: fan side: -1
Power mode error.
G-mode is On
Current TCC is 101 (max 100)";

    let snapshot = fan_output::parse_snapshot(text)?;

    let fan = snapshot.fans.first().ok_or(BackendError::Unavailable)?;
    assert_eq!(
        (fan.rpm, fan.boost, fan.percent_of_max()),
        (None, None, None)
    );
    let sensor = snapshot.temperatures.first();
    assert_eq!(sensor.map(|s| s.name.as_str()), Some("Room: fan side"));
    assert!(sensor.is_some_and(|s| s.temperature.is_none()));
    assert_eq!((snapshot.power_mode, snapshot.g_mode), (None, None));
    assert_eq!((snapshot.tcc, snapshot.xmp_profile), (None, None));
    Ok(())
}

#[test]
fn stops_after_the_probe_on_unsupported_hardware() {
    for probe in [
        "AlienFan-CLI v10.2.0\nHardware not compatible.\n",
        "AlienFan-CLI v10.2.0\nAlienware system, Hardware not compatible.\n",
    ] {
        let (backend, calls) = fan_backend(0, probe, "");

        let result = backend.thermal_snapshot();

        assert!(matches!(result, Err(BackendError::NoFanDevice)));
        assert_eq!(calls_of(&calls), [Vec::<String>::new()]);
    }
}

#[test]
fn asks_for_tcc_and_xmp_only_when_the_banner_lists_them() {
    let probe = "Supported hardware (1) detected, 1 fans, 0 sensors, 1 power states.";
    let (backend, calls) = fan_backend(0, probe, "");

    let result = backend.thermal_snapshot();

    assert!(result.is_err());
    let sent = calls_of(&calls).pop().unwrap_or_default();
    assert!(!sent.iter().any(|arg| arg == "gettcc" || arg == "getxmp"));
}

#[test]
fn reports_a_crash_without_partial_data_and_probes_again() {
    let (backend, calls) = fan_backend(-1_073_741_819, PROBE, SNAPSHOT);

    let first = backend.thermal_snapshot();
    let second = backend.thermal_snapshot();

    assert!(matches!(first, Err(BackendError::Crashed { .. })));
    assert!(matches!(second, Err(BackendError::Crashed { .. })));
    assert_eq!(calls_of(&calls).len(), 4);
}

#[test]
fn rejects_truncated_output() {
    let cut = SNAPSHOT.split("Power mode").next().unwrap_or_default();

    let result = fan_output::parse_snapshot(cut);

    assert!(matches!(result, Err(BackendError::UnexpectedOutput(_))));
}

#[test]
fn never_starts_the_lighting_tool_without_a_listed_device() {
    let (run_fan, _) = scripted(0, "", "");
    let (run_rgb, calls) = scripted(0, "", RGB_STATUS);
    let backend = backend(run_fan, run_rgb, || false);

    let result = backend.lighting_inventory();

    assert!(matches!(result, Err(BackendError::LightingUnavailable)));
    assert!(calls_of(&calls).is_empty());
}

#[test]
fn reads_the_lighting_inventory_through_the_low_level_path() -> Result<(), BackendError> {
    let (run_fan, _) = scripted(0, "", "");
    let (run_rgb, calls) = scripted(0, "", RGB_STATUS);
    let backend = backend(run_fan, run_rgb, || true);

    let inventory = backend.lighting_inventory()?;

    assert_eq!(calls_of(&calls), [["lowlevel", "status"]]);
    let mouse = inventory.devices.get(1).ok_or(BackendError::Unavailable)?;
    assert_eq!(mouse.name, "Mouse, with, commas");
    assert_eq!(mouse.api_version, None);
    assert!(mouse.lights.first().is_some_and(|light| light.indicator));
    assert_eq!(
        inventory.zones.first().map(|zone| zone.light_count),
        Some(2)
    );
    Ok(())
}

#[test]
fn a_known_model_is_completed_for_the_page_and_before_a_write() -> Result<(), BackendError> {
    const STATUS: &str = "USB Device selected\n\
        Device #0 - Alienware AW-ELC, VID#6268, PID#1361, APIv4, 1 lights\n  \
        Light ID#0 - \n\
        Done.\n";
    let (run_fan, _) = scripted(0, "", "");
    let (run_rgb, _) = scripted(0, "", STATUS);
    let mut backend = backend(run_fan, run_rgb, || true);
    backend.system_model = || Some("Alienware m16 R1".to_owned());

    let shown = backend.lighting_inventory()?;

    assert_eq!(
        shown.devices.first().map(|device| device.lights.len()),
        Some(4)
    );
    assert_eq!(backend.state_for_write()?.inventory, shown);
    Ok(())
}

#[test]
fn refuses_lighting_output_that_is_cut_off_or_not_low_level() {
    let cut = RGB_STATUS.trim_end_matches("Done.");
    let high_level = RGB_STATUS.replace("USB Device selected\n", "");
    let none = "alienrgb-cli v10.2.1\nLight devices not found, exiting!\n";

    assert!(rgb_output::parse_status(cut).is_err());
    assert!(rgb_output::parse_status(&high_level).is_err());
    assert!(matches!(
        rgb_output::parse_status(none),
        Err(BackendError::NoLightDevice)
    ));
}

#[test]
fn maps_start_failures_to_their_own_errors() {
    let spawn = |source| ProcessError::Spawn {
        program: "tool".into(),
        source,
    };

    assert!(matches!(
        backend_error(spawn(io::Error::from_raw_os_error(740))),
        BackendError::NotAdministrator
    ));
    assert!(matches!(
        backend_error(spawn(io::ErrorKind::NotFound.into())),
        BackendError::Unavailable
    ));
}

#[test]
fn refuses_a_read_while_another_is_running() {
    let (backend, _) = fan_backend(0, PROBE, SNAPSHOT);
    let _running = backend.fans.lock();

    assert!(matches!(
        backend.thermal_snapshot(),
        Err(BackendError::Busy)
    ));
}

#[test]
fn banner_lists_every_capability() -> Result<(), BackendError> {
    let line = "Supported hardware (1) detected, 2 fans, 3 sensors, 4 power states, Lights.";

    let capabilities = fan_output::parse_probe(line)?;

    assert_eq!(
        capabilities,
        Capabilities {
            fan_count: 2,
            sensor_count: 3,
            power_state_count: 4,
            g_mode: false,
            tcc: false,
            xmp: false,
            lights: true,
        }
    );
    Ok(())
}

#[test]
fn a_failed_raw_boost_read_hides_the_cooked_value() -> Result<(), BackendError> {
    let text = "Supported hardware (1) detected, 1 fans, 0 sensors, 1 power states, TCC, XMP.
Fan 0 RPM: 2000
Fan 0 Max. RPM: 5000
Fan 0 boost: 0
Fan 0 boost: -1
Power mode: Manual (0)
G-mode is Off
Current TCC is 100 (max 255)
Current XMP profile is -1";

    let snapshot = fan_output::parse_snapshot(text)?;

    let fan = snapshot.fans.first().ok_or(BackendError::Unavailable)?;
    assert_eq!((fan.boost, fan.raw_boost), (None, None));
    assert_eq!((snapshot.tcc, snapshot.xmp_profile), (None, None));
    // The banner does not list G-mode.
    assert_eq!(snapshot.g_mode, None);
    Ok(())
}

#[test]
fn reports_g_mode_only_when_it_matches_the_power_mode() -> Result<(), BackendError> {
    for (mode, line, expected) in [
        ("G-Mode (ab)", "G-mode is On", Some(true)),
        ("Level 160 (a0)", "G-mode is Off", Some(false)),
        ("Level 160 (a0)", "G-mode is On", None),
        ("G-Mode (ab)", "G-mode is Off", None),
    ] {
        let text = format!(
            "Supported hardware (1) detected, 0 fans, 0 sensors, 1 power states, G-Mode.
Power mode: {mode}
{line}"
        );

        assert_eq!(fan_output::parse_snapshot(&text)?.g_mode, expected);
    }
    Ok(())
}

#[test]
fn the_longest_read_allows_two_process_timeouts() {
    let idle = || Box::new(|_: &Path, _: &[&str]| Err(ProcessError::StillRunning));
    let mut backend = CliBackend::with_runners(
        "fan".into(),
        "rgb".into(),
        idle(),
        idle(),
        || false,
        no_power_cfg(),
    );
    backend.process_timeout = Duration::from_secs(30);

    assert!(backend.max_read_time() >= Duration::from_secs(60));
}

/// Thirteen sensors, as on the machine where one reported 830835595.
fn thirteen_sensors(second: &str) -> String {
    let mut text = String::from(
        "Supported hardware (1) detected, 0 fans, 13 sensors, 4 power states.\n\
         CPU Internal Thermistor: 54\n",
    );
    text.push_str(&format!("GPU Internal Thermistor: {second}\n"));
    for index in 0..11 {
        text.push_str(&format!("ESIF sensor {index}: 40\n"));
    }
    text.push_str("Power mode: Level 160 (a0)\nG-mode is Off");
    text
}

#[test]
fn one_implausible_temperature_leaves_the_others() -> Result<(), BackendError> {
    let bad = ["830835595", "99999999999999999999", "151", "0", "-1", "-40"];
    for value in bad {
        let snapshot = fan_output::parse_snapshot(&thirteen_sensors(value))?;

        let read: Vec<bool> = snapshot
            .temperatures
            .iter()
            .map(|sensor| sensor.temperature.is_some())
            .collect();
        let expected: Vec<bool> = (0..13).map(|index| index != 1).collect();
        assert_eq!(read, expected, "{value}");
    }
    for value in ["1", "150"] {
        let snapshot = fan_output::parse_snapshot(&thirteen_sensors(value))?;

        let second = snapshot.temperatures.get(1);
        assert!(second.is_some_and(|sensor| sensor.temperature.is_some()));
    }
    Ok(())
}

#[test]
fn a_temperature_that_is_not_a_number_is_still_an_error() {
    let result = fan_output::parse_snapshot(&thirteen_sensors("hot"));

    assert!(matches!(result, Err(BackendError::UnexpectedOutput(_))));
}

#[test]
fn implausible_fan_and_memory_values_are_no_reading() -> Result<(), BackendError> {
    let text = "Supported hardware (1) detected, 2 fans, 0 sensors, 4 power states, TCC, XMP.
Fan CPU 0 RPM: 830835595
Fan GPU 1 RPM: 2100
Fan CPU 0 Max. RPM: 99999999999999999999
Fan GPU 1 Max. RPM: 5000
Fan CPU 0 boost: 256
Fan GPU 1 boost: 40
Fan CPU 0 boost: 0
Fan GPU 1 boost: 830835595
Power mode: Level 160 (a0)
G-mode is Off
Current TCC is 100 (max 200)
Current XMP profile is 830835595";

    let snapshot = fan_output::parse_snapshot(text)?;

    let values: Vec<_> = snapshot
        .fans
        .iter()
        .map(|fan| (fan.rpm, fan.max_rpm, fan.boost, fan.raw_boost))
        .collect();
    let other_fan = (Some(Rpm::new(2100)), Some(Rpm::new(5000)), None, None);
    assert_eq!(values, [(None, None, None, Some(0)), other_fan]);
    assert_eq!((snapshot.tcc, snapshot.xmp_profile), (None, None));
    Ok(())
}

/// The pages build a slider from the range.
#[test]
fn a_temperature_range_the_wrong_way_round_is_not_one() {
    let refused = |range| {
        super::fan_output::parse_write(&format!(
            "{PROBE}\nIncorrect TCC value - should be in [{range}]"
        ))
    };

    assert!(matches!(
        refused("80..100"),
        Err(BackendError::TccOutOfRange { min: 80, max: 100 })
    ));
    assert!(matches!(
        refused("100..80"),
        Err(BackendError::UnexpectedOutput(_))
    ));
}
