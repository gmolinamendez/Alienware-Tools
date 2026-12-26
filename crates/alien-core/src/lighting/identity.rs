use crate::DetectedDevice;

/// USB identity of a light device. Unlike `DetectedDevice::index`, it does not
/// depend on the order of enumeration. Two identical devices share it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceId {
    pub vendor_id: u16,
    pub product_id: u16,
}

impl DeviceId {
    /// The `<devID>` of the `Light<devID>-<lightID>` registry keys, `(vid << 16) | pid`
    /// (docs/architecture/backend-contract.md, section 5.2).
    pub fn registry_id(self) -> u32 {
        (u32::from(self.vendor_id) << 16) | u32::from(self.product_id)
    }
}

/// One light on one device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LightAddress {
    pub device: DeviceId,
    pub light: u8,
}

impl DetectedDevice {
    pub fn id(&self) -> DeviceId {
        DeviceId {
            vendor_id: self.vendor_id,
            product_id: self.product_id,
        }
    }

    /// A device that is known from its mapping but not connected has no API version.
    pub fn is_present(&self) -> bool {
        self.api_version.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(api_version: Option<u8>) -> DetectedDevice {
        DetectedDevice {
            index: 0,
            name: String::new(),
            vendor_id: 0x187c,
            product_id: 0x0550,
            api_version,
            lights: Vec::new(),
        }
    }

    #[test]
    fn device_is_present_only_with_an_api_version() {
        assert!(device(Some(4)).is_present());
        assert!(!device(None).is_present());
    }

    #[test]
    fn registry_id_packs_vendor_above_product() {
        assert_eq!(device(None).id().registry_id(), 0x187c_0550);
    }
}
