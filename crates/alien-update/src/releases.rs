//! The release list of GitHub. None of it is signed: it only says which
//! release to look at, and gives the text of "What is new".

use serde::Deserialize;

use crate::{MANIFEST_FILE, SETUP_FILE, SIGNATURE_FILE, UpdateError, Version};

const NOTES_CHARACTERS: usize = 4000;
const NOTES_HEADING: &str = "## What is new";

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

/// The "What is new" part of a release page, or the whole page without one, as
/// text to show in a window: no control characters, and not endless.
fn plain(page: &str) -> String {
    let news = page.split_once(NOTES_HEADING).map_or(page, |(_, rest)| {
        rest.split_once("\n## ").map_or(rest, |(news, _)| news)
    });
    news.trim()
        .chars()
        .filter(|&character| character == '\n' || !character.is_control())
        .take(NOTES_CHARACTERS)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_news_of_a_release_page_is_shown_as_plain_text() {
        let page = "Unofficial.\r\n\r\n## What is new\r\n\r\n- A\u{1b}[2J\r\n\r\n## Install\r\nx";
        assert_eq!(plain(page), "- A[2J");
        assert_eq!(plain("no heading"), "no heading");
    }
}
