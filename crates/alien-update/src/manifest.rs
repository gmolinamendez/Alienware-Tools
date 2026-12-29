//! What the release workflow signs. Nothing in it is read before the
//! signature over its bytes has been checked.

use serde::Deserialize;

use crate::key::{PublicKey, from_hex};
use crate::{REPOSITORY, SETUP_FILE, UpdateError, Version};

/// Far above the setup program, to stop a wrong release early.
pub(crate) const LARGEST_SETUP: u64 = 200 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: u32,
    repository: String,
    version: String,
    file: String,
    size: u64,
    sha256: String,
}

pub(crate) struct Setup {
    pub size: u64,
    pub sha256: [u8; 32],
}

/// The setup program of release `version`, as the owner signed it. The version
/// inside must be the one of the release, so that an old signed manifest
/// cannot be offered again as something newer.
pub(crate) fn verified(
    bytes: &[u8],
    signature: &[u8],
    key: &PublicKey,
    version: Version,
) -> Result<Setup, UpdateError> {
    key.verify(bytes, signature)?;
    let manifest: Manifest = serde_json::from_slice(bytes).map_err(|_| UpdateError::Manifest)?;
    let fits = manifest.format == 1
        && manifest.repository == REPOSITORY
        && Version::parse(&manifest.version) == Some(version)
        && manifest.file == SETUP_FILE
        && (1..=LARGEST_SETUP).contains(&manifest.size);
    let sha256 = from_hex(&manifest.sha256).filter(|_| fits);
    Ok(Setup {
        size: manifest.size,
        sha256: sha256.ok_or(UpdateError::Manifest)?,
    })
}
