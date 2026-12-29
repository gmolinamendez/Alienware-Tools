//! The release list of GitHub. None of it is signed: it only says which
//! release to look at, and gives the text of "What is new".

use serde::Deserialize;

use crate::{MANIFEST_FILE, SETUP_FILE, SIGNATURE_FILE, UpdateError, Version};

const NOTES_CHARACTERS: usize = 4000;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    body: Option<String>,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
}

pub(crate) struct Candidate {
    pub version: Version,
    pub notes: String,
}

/// The newest release after `current` that can be installed by an update.
/// Releases from before updates have no manifest and are passed over.
pub(crate) fn newest_after(
    list: &[u8],
    current: Version,
) -> Result<Option<Candidate>, UpdateError> {
    let releases: Vec<Release> =
        serde_json::from_slice(list).map_err(|_| UpdateError::ReleaseList)?;
    let newest = releases
        .into_iter()
        .filter(|release| !release.draft && is_complete(&release.assets))
        .filter_map(|release| {
            let version = Version::from_tag(&release.tag_name)?;
            (version > current).then(|| Candidate {
                version,
                notes: plain(release.body.as_deref().unwrap_or_default()),
            })
        })
        .max_by_key(|candidate| candidate.version);
    Ok(newest)
}

fn is_complete(assets: &[Asset]) -> bool {
    [SETUP_FILE, MANIFEST_FILE, SIGNATURE_FILE]
        .iter()
        .all(|wanted| assets.iter().any(|asset| asset.name == *wanted))
}

/// Text to show in a window: no control characters, and not endless.
fn plain(notes: &str) -> String {
    notes
        .chars()
        .filter(|&character| character == '\n' || !character.is_control())
        .take(NOTES_CHARACTERS)
        .collect()
}
