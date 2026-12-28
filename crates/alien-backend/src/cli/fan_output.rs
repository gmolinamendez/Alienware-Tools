//! Parsers for what `alienfan-cli` prints.

use std::iter::Peekable;
use std::ops::RangeInclusive;
use std::str::Lines;

use alien_core::{
    Capabilities, Celsius, FanReading, FanRole, PowerMode, Rpm, TccReading, TemperatureReading,
    ThermalSnapshot,
};

use crate::BackendError;

const SUPPORTED: &str = "Supported hardware (";

// A number outside its range is no reading. The tool passes on whatever the
// firmware and the drivers report, which can be nonsense for one sensor.
/// Degrees Celsius. The vendor's library drops values above 150 for its own
/// sensors only; the fan loop already treats 0 and below as unread.
const TEMPERATURES: RangeInclusive<i64> = 1..=150;
const FAN_SPEEDS: RangeInclusive<i64> = 0..=20_000;
/// Percent, or the raw byte. Both can exceed 100.
const BOOSTS: RangeInclusive<i64> = 0..=255;
const HIGHEST_TCC: u8 = 150;
const XMP_PROFILES: RangeInclusive<i64> = 0..=2;

/// Reads the probe line. Everything after it (the usage text) is ignored.
pub(super) fn parse_probe(text: &str) -> Result<Capabilities, BackendError> {
    for line in text.lines() {
        if line.ends_with("Hardware not compatible.") {
            return Err(BackendError::NoFanDevice);
        }
        if line.starts_with(SUPPORTED) {
            return parse_banner(line).ok_or(unexpected("probe line"));
        }
    }
    Err(unexpected("no probe line"))
}

fn parse_banner(line: &str) -> Option<Capabilities> {
    let (_, detected) = line.split_once(") detected, ")?;
    let mut parts = detected.strip_suffix('.')?.split(", ");
    let mut count = |unit: &str| parts.next()?.strip_suffix(unit)?.parse().ok();
    let fan_count = count(" fans")?;
    let sensor_count = count(" sensors")?;
    let power_state_count = count(" power states")?;
    let features: Vec<&str> = parts.collect();
    Some(Capabilities {
        fan_count,
        sensor_count,
        power_state_count,
        g_mode: features.contains(&"G-Mode"),
        tcc: features.contains(&"TCC"),
        xmp: features.contains(&"XMP"),
        lights: features.contains(&"Lights"),
    })
}

/// Reads the answer to the snapshot commands. The counts come from the banner
/// of this same run, and the order of the lines is the order of the commands:
/// cooked and raw boost lines can only be told apart that way.
pub(super) fn parse_snapshot(text: &str) -> Result<ThermalSnapshot, BackendError> {
    let capabilities = parse_probe(text)?;
    let mut lines = text.lines().peekable();
    lines
        .by_ref()
        .find(|line| line.starts_with(SUPPORTED))
        .ok_or(unexpected("no probe line"))?;

    let fans = parse_fans(&mut lines, capabilities.fan_count)?;
    let temperatures = parse_temperatures(&mut lines, capabilities.sensor_count)?;
    let power_mode = parse_power_mode(next(&mut lines)?)?;
    let g_mode = parse_g_mode(next(&mut lines)?)?;
    let tcc = if capabilities.tcc {
        parse_tcc(next(&mut lines)?)?
    } else {
        None
    };
    let xmp_profile = if capabilities.xmp {
        parse_xmp(next(&mut lines)?)?
    } else {
        None
    };

    Ok(ThermalSnapshot {
        fans,
        temperatures,
        // The tool reads the power mode again for this line, and reports
        // G-mode as on if that second read fails.
        g_mode: Some(g_mode).filter(|&on| {
            let agrees = |mode: &PowerMode| on == (mode.raw == PowerMode::G_MODE_RAW);
            capabilities.g_mode && power_mode.as_ref().is_some_and(agrees)
        }),
        power_mode,
        tcc,
        xmp_profile,
    })
}

/// Reads the answer to a single write command. Returns the mode code a power
/// mode write announces. Success messages are not proof of anything.
pub(super) fn parse_write(text: &str) -> Result<Option<u8>, BackendError> {
    parse_probe(text)?;
    let mut announced = None;
    for line in text.lines() {
        if let Some(range) = line.strip_prefix("Incorrect TCC value - should be in [") {
            return Err(parse_tcc_range(range).ok_or(unexpected("TCC range"))?);
        }
        let refused = matches!(
            line,
            "Unlock failed!" | "Power mode error." | "XMP switch locked"
        );
        if refused || line.starts_with("Unknown command") || line.contains(": Incorrect arg") {
            return Err(BackendError::Rejected);
        }
        if line.starts_with("Power mode set to ") {
            announced = line
                .strip_suffix(')')
                .and_then(|rest| rest.rsplit_once(" ("))
                .and_then(|(_, raw)| u8::from_str_radix(raw, 16).ok());
        }
    }
    Ok(announced)
}

fn parse_tcc_range(range: &str) -> Option<BackendError> {
    let (min, max) = range.strip_suffix(']')?.split_once("..")?;
    let (min, max) = (min.parse().ok()?, max.parse().ok()?);
    // The pages build a slider from these.
    (min <= max).then_some(BackendError::TccOutOfRange { min, max })
}

type Cursor<'a> = Peekable<Lines<'a>>;

struct FanLine {
    role: FanRole,
    index: usize,
    /// `None` for a failed read, printed as a negative number, and for a
    /// number outside its range.
    value: Option<u32>,
}

fn next<'a>(lines: &mut Cursor<'a>) -> Result<&'a str, BackendError> {
    lines.next().ok_or(unexpected("output ended early"))
}

fn parse_fans(lines: &mut Cursor, count: usize) -> Result<Vec<FanReading>, BackendError> {
    let rpm = fan_block(lines, "RPM", count, FAN_SPEEDS)?;
    let max_rpm = fan_block(lines, "Max. RPM", count, FAN_SPEEDS)?;
    let boost = fan_block(lines, "boost", count, BOOSTS)?;
    let raw_boost = fan_block(lines, "boost", count, BOOSTS)?;

    let readings = rpm.iter().zip(max_rpm).zip(boost.iter().zip(raw_boost));
    Ok(readings
        .map(|((rpm, max_rpm), (boost, raw_boost))| FanReading {
            index: rpm.index,
            role: rpm.role,
            rpm: rpm.value.map(Rpm::new),
            max_rpm: max_rpm.value.map(Rpm::new),
            // A failed raw read makes the scaled value meaningless too.
            boost: raw_boost.value.and(boost.value),
            raw_boost: raw_boost.value,
        })
        .collect())
}

/// One line per fan, in index order.
fn fan_block(
    lines: &mut Cursor,
    kind: &str,
    count: usize,
    range: RangeInclusive<i64>,
) -> Result<Vec<FanLine>, BackendError> {
    let mut block = Vec::new();
    for index in 0..count {
        let fan = parse_fan_line(next(lines)?, kind, &range)
            .filter(|fan| fan.index == index)
            .ok_or(unexpected("fan line"))?;
        block.push(fan);
    }
    Ok(block)
}

fn parse_fan_line(line: &str, kind: &str, range: &RangeInclusive<i64>) -> Option<FanLine> {
    let rest = line.strip_prefix("Fan")?;
    let (role, rest) = if let Some(rest) = rest.strip_prefix(" CPU ") {
        (FanRole::Cpu, rest)
    } else if let Some(rest) = rest.strip_prefix(" GPU ") {
        (FanRole::Gpu, rest)
    } else {
        (FanRole::Other, rest.strip_prefix(' ')?)
    };
    let (index, rest) = rest.split_once(' ')?;
    let value = reading(rest.strip_prefix(kind)?.strip_prefix(": ")?, range)?;
    Some(FanLine {
        role,
        index: index.parse().ok()?,
        value: value.and_then(|value| u32::try_from(value).ok()),
    })
}

fn parse_temperatures(
    lines: &mut Cursor,
    count: usize,
) -> Result<Vec<TemperatureReading>, BackendError> {
    let mut temperatures = Vec::new();
    for _ in 0..count {
        let (name, degrees) = next(lines)?
            .rsplit_once(": ")
            .ok_or(unexpected("temperature line"))?;
        let degrees = reading(degrees, &TEMPERATURES).ok_or(unexpected("temperature value"))?;
        temperatures.push(TemperatureReading {
            name: name.to_owned(),
            temperature: degrees
                .and_then(|degrees| u8::try_from(degrees).ok())
                .and_then(|degrees| Celsius::new(f32::from(degrees)).ok()),
        });
    }
    Ok(temperatures)
}

fn parse_power_mode(line: &str) -> Result<Option<PowerMode>, BackendError> {
    if line == "Power mode error." {
        return Ok(None);
    }
    let mode = line
        .strip_prefix("Power mode: ")
        .and_then(|rest| rest.strip_suffix(')')?.rsplit_once(" ("))
        .and_then(|(name, raw)| {
            Some(PowerMode {
                name: name.to_owned(),
                raw: u8::from_str_radix(raw, 16).ok()?,
            })
        });
    mode.map(Some).ok_or(unexpected("power mode line"))
}

fn parse_g_mode(line: &str) -> Result<bool, BackendError> {
    match line {
        "G-mode is On" => Ok(true),
        "G-mode is Off" => Ok(false),
        _ => Err(unexpected("G-mode line")),
    }
}

fn parse_tcc(line: &str) -> Result<Option<TccReading>, BackendError> {
    let (current, max) = line
        .strip_prefix("Current TCC is ")
        .and_then(|rest| rest.strip_suffix(')')?.split_once(" (max "))
        .ok_or(unexpected("TCC line"))?;
    // A failed read prints a value above the maximum, or a maximum of 255.
    Ok(current
        .parse()
        .ok()
        .zip(max.parse().ok())
        .filter(|&(current, max): &(u8, u8)| current <= max && max <= HIGHEST_TCC)
        .map(|(current, max)| TccReading { current, max }))
}

fn parse_xmp(line: &str) -> Result<Option<u8>, BackendError> {
    let value = line
        .strip_prefix("Current XMP profile is ")
        .and_then(|value| reading(value, &XMP_PROFILES))
        .ok_or(unexpected("XMP line"))?;
    Ok(value.and_then(|value| u8::try_from(value).ok()))
}

/// `None` if the text is not a whole number, which means the line is not what
/// it should be. `Some(None)` if the number is outside `range`, however large.
fn reading(text: &str, range: &RangeInclusive<i64>) -> Option<Option<i64>> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let is_number = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
    is_number.then(|| text.parse().ok().filter(|value| range.contains(value)))
}

fn unexpected(what: &'static str) -> BackendError {
    BackendError::UnexpectedOutput(what)
}
