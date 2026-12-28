//! Parser for the output of `alienrgb-cli lowlevel status`.

use alien_core::{DetectedDevice, DetectedLight, DetectedZone, LightingInventory};

use crate::BackendError;

pub(super) fn parse_status(text: &str) -> Result<LightingInventory, BackendError> {
    let mut lines = text.lines();
    if text
        .lines()
        .any(|line| line.starts_with("Light devices not found"))
    {
        return Err(BackendError::NoLightDevice);
    }
    // This line proves the low-level path ran, and not the LightFX one.
    lines
        .by_ref()
        .find(|line| *line == "USB Device selected")
        .ok_or(unexpected("low-level path not confirmed"))?;

    let mut inventory = LightingInventory {
        devices: Vec::new(),
        zones: Vec::new(),
        keyboard_not_found: false,
        names_unchecked: false,
    };
    for line in lines {
        if line == "Done." {
            return Ok(inventory);
        }
        if let Some(light) = line.strip_prefix("  Light ID#") {
            let light = parse_light(light).ok_or(unexpected("light line"))?;
            let device = inventory.devices.last_mut();
            device
                .ok_or(unexpected("light before device"))?
                .lights
                .push(light);
        } else if let Some(device) = line.strip_prefix("Device #") {
            let device = parse_device(device).ok_or(unexpected("device line"))?;
            inventory.devices.push(device);
        } else if let Some(zone) = line.strip_prefix("  Zone #") {
            let zone = parse_zone(zone).ok_or(unexpected("zone line"))?;
            inventory.zones.push(zone);
        } else if !line.ends_with(" zones:") {
            return Err(unexpected("unknown line"));
        }
    }
    Err(unexpected("output ended early"))
}

/// `<index> - <name>, VID#<n>, PID#<n>, <APIvN|Inactive>, <n> lights[ (inactive)]`,
/// read from the right because the name may contain commas.
fn parse_device(text: &str) -> Option<DetectedDevice> {
    let (index, rest) = text.split_once(" - ")?;
    let mut fields = rest.rsplitn(5, ", ");
    let _light_count = fields.next()?;
    let api = fields.next()?;
    let product_id = fields.next()?.strip_prefix("PID#")?.parse().ok()?;
    let vendor_id = fields.next()?.strip_prefix("VID#")?.parse().ok()?;
    let api_version = match api {
        "Inactive" => None,
        _ => Some(api.strip_prefix("APIv")?.parse().ok()?),
    };
    Some(DetectedDevice {
        index: index.parse().ok()?,
        name: fields.next()?.to_owned(),
        vendor_id,
        product_id,
        api_version,
        lights: Vec::new(),
    })
}

fn parse_light(text: &str) -> Option<DetectedLight> {
    let (id, mut name) = text.split_once(" - ")?;
    let mut strip_flag = |flag: &str| match name.strip_suffix(flag) {
        Some(rest) => {
            name = rest;
            true
        }
        None => false,
    };
    // The tool prints the power flag first, so strip it last.
    let indicator = strip_flag(" (Indicator)");
    let power_button = strip_flag(" (Power button)");
    Some(DetectedLight {
        id: id.parse().ok()?,
        name: name.to_owned(),
        power_button,
        indicator,
    })
}

fn parse_zone(text: &str) -> Option<DetectedZone> {
    let (id, rest) = text.split_once(" (")?;
    let (light_count, name) = rest.split_once(" lights) - ")?;
    Some(DetectedZone {
        id: id.parse().ok()?,
        name: name.to_owned(),
        light_count: light_count.parse().ok()?,
    })
}

fn unexpected(what: &'static str) -> BackendError {
    BackendError::UnexpectedOutput(what)
}
