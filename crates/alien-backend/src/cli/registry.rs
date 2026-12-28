//! Decides, with read access only, whether `alienrgb-cli lowlevel status` is
//! certain to stay on the low-level path. `lowlevel` does nothing unless the
//! tool loads at least one device from its registry key, and `status` then
//! takes the LightFX path, which writes.

/// The tool reads names and values into buffers of this size and stops at the
/// first one that does not fit.
const TOOL_BUFFER_BYTES: usize = 255;
const DEVICE_VALUE_PREFIXES: [&str; 3] = ["Dev#", "DevWhite#", "DevBright#"];

/// A missing key, or anything unreadable or unclear, counts as no device.
#[cfg(windows)]
pub(super) fn registry_lists_light_device() -> bool {
    let Ok(key) = windows_registry::CURRENT_USER.open(r"SOFTWARE\Alienfx_SDK") else {
        return false;
    };
    let Ok(subkeys) = key.keys() else {
        return false;
    };
    let Ok(values) = key.values() else {
        return false;
    };
    let subkeys: Vec<String> = subkeys.collect();
    let values: Vec<(String, usize)> = values.map(|(name, value)| (name, value.len())).collect();
    lists_a_device(&subkeys, &values)
}

#[cfg(not(windows))]
pub(super) fn registry_lists_light_device() -> bool {
    false
}

/// The model name the firmware gave Windows, for example "Alienware m16 R1".
pub(super) fn system_model() -> Option<String> {
    bios_value("SystemProductName")
}

pub(super) fn bios_version() -> Option<String> {
    bios_value("BIOSVersion")
}

#[cfg(windows)]
fn bios_value(name: &str) -> Option<String> {
    let key = windows_registry::LOCAL_MACHINE.open(r"HARDWARE\DESCRIPTION\System\BIOS");
    key.and_then(|key| key.get_string(name)).ok()
}

#[cfg(not(windows))]
fn bios_value(_: &str) -> Option<String> {
    None
}

/// The power mode index `alienfan-cli` applies when G-mode is turned off. Like
/// the tool, takes 0 if the value cannot be read.
#[cfg(windows)]
pub(super) fn stored_power_stage() -> u8 {
    let stage = windows_registry::CURRENT_USER
        .open(r"SOFTWARE\Alienfan")
        .and_then(|key| key.get_u32("LastPowerStage"));
    // The tool uses the lowest byte.
    stage.map_or(0, |stage| stage.to_le_bytes()[0])
}

#[cfg(not(windows))]
pub(super) fn stored_power_stage() -> u8 {
    0
}

/// `values` holds each value's name and data size. The order the tool reads
/// entries in is not known, so a light subkey only counts if it can read every
/// subkey name, and a device value only if it can read every value.
fn lists_a_device(subkeys: &[String], values: &[(String, usize)]) -> bool {
    let fits = |length: usize| length < TOOL_BUFFER_BYTES;
    let subkeys_readable = subkeys.iter().all(|name| fits(name.len()));
    let values_readable = values
        .iter()
        .all(|(name, size)| fits(name.len()) && fits(*size));
    (subkeys_readable && subkeys.iter().any(|name| is_light_key(name)))
        || (values_readable && values.iter().any(|(name, _)| is_device_value(name)))
}

/// `Light<device id>-<light id>`
fn is_light_key(name: &str) -> bool {
    name.strip_prefix("Light")
        .and_then(|ids| ids.split_once('-'))
        .is_some_and(|(device, light)| device.parse::<u32>().is_ok() && light.parse::<u8>().is_ok())
}

/// `Dev#<vendor id>_<product id>` and its two siblings.
fn is_device_value(name: &str) -> bool {
    DEVICE_VALUE_PREFIXES
        .iter()
        .filter_map(|prefix| name.strip_prefix(prefix))
        .filter_map(|ids| ids.split_once('_'))
        .any(|(vendor, product)| vendor.parse::<u16>().is_ok() && product.parse::<u16>().is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decide(subkeys: &[&str], values: &[(&str, usize)]) -> bool {
        let subkeys: Vec<String> = subkeys.iter().map(ToString::to_string).collect();
        let values: Vec<(String, usize)> = values
            .iter()
            .map(|&(name, size)| (name.to_owned(), size))
            .collect();
        lists_a_device(&subkeys, &values)
    }

    #[test]
    fn a_light_key_or_a_device_value_lists_a_device() {
        assert!(decide(&["Light409732432-0"], &[]));
        assert!(decide(&[], &[("Dev#6268_1360", 20)]));
        assert!(decide(&[], &[("DevWhite#6268_1360", 4)]));
        assert!(decide(&[], &[("DevBright#6268_1360", 4)]));
    }

    #[test]
    fn anything_else_is_not_proof() {
        assert!(!decide(&[], &[]));
        assert!(!decide(&["Group65537", "Grid1", "Light-1", "Lights"], &[]));
        assert!(!decide(&[], &[("Dev#", 4), ("Dev#6268", 4), ("Other", 4)]));
        assert!(!decide(&[], &[("Dev#6268_1360", 20), ("Junk", 300)]));
        assert!(!decide(&["Light1-0", &"x".repeat(255)], &[]));
    }
}
