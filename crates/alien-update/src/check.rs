use crate::manifest::{self, Setup};
use crate::releases::newest_after;
use crate::transport::read_at_most;
use crate::{
    MANIFEST_FILE, PublicKey, REPOSITORY, SETUP_FILE, SIGNATURE_FILE, Transport, UpdateError,
    Version,
};

const LIST_LIMIT: u64 = 4 * 1024 * 1024;
const MANIFEST_LIMIT: u64 = 4 * 1024;
const SIGNATURE_BYTES: u64 = 64;

/// A newer version whose manifest the owner signed.
pub struct Update {
    pub version: Version,
    /// Plain text of the release page. Not signed: to show, nothing else.
    pub notes: String,
    pub(crate) setup: Setup,
}

impl Update {
    pub(crate) fn setup_address(&self) -> String {
        asset_address(self.version, SETUP_FILE)
    }
}

/// The newest signed version after `current`, or `None` when there is none.
pub fn check(
    transport: &dyn Transport,
    key: &PublicKey,
    current: Version,
) -> Result<Option<Update>, UpdateError> {
    let list = format!("https://api.github.com/repos/{REPOSITORY}/releases?per_page=30");
    let list = read_at_most(transport, &list, LIST_LIMIT)?;
    let Some(release) = newest_after(&list, current)? else {
        return Ok(None);
    };
    let asset = |name, limit| read_at_most(transport, &asset_address(release.version, name), limit);
    let setup = manifest::verified(
        &asset(MANIFEST_FILE, MANIFEST_LIMIT)?,
        &asset(SIGNATURE_FILE, SIGNATURE_BYTES)?,
        key,
        release.version,
    )?;
    Ok(Some(Update {
        version: release.version,
        notes: release.notes,
        setup,
    }))
}

/// Built here from fixed parts. No address of the release list is used.
fn asset_address(version: Version, name: &str) -> String {
    let tag = version.tag();
    format!("https://github.com/{REPOSITORY}/releases/download/{tag}/{name}")
}
