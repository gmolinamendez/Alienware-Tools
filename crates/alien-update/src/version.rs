use std::fmt;

/// `major.minor.patch.preview`, as the Windows file version has it. A later
/// preview of the same version is newer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u16; 4]);

impl Version {
    /// `0.1.0.2`, as the manifest and the build say it.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.');
        let mut numbers = [0; 4];
        for number in &mut numbers {
            *number = whole(parts.next()?)?;
        }
        parts.next().is_none().then_some(Self(numbers))
    }

    /// `v0.1.0-preview.2`, as a release is tagged.
    pub(crate) fn from_tag(tag: &str) -> Option<Self> {
        let (release, preview) = tag.strip_prefix('v')?.split_once("-preview.")?;
        Self::parse(&format!("{release}.{preview}"))
    }

    pub(crate) fn tag(self) -> String {
        let [major, minor, patch, preview] = self.0;
        format!("v{major}.{minor}.{patch}-preview.{preview}")
    }
}

/// Digits only, with no leading zero, so that each number has one spelling.
fn whole(text: &str) -> Option<u16> {
    let plain = text.bytes().all(|byte| byte.is_ascii_digit());
    let padded = text.len() > 1 && text.starts_with('0');
    (plain && !padded).then(|| text.parse().ok()).flatten()
}

impl fmt::Display for Version {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [major, minor, patch, preview] = self.0;
        write!(to, "{major}.{minor}.{patch}.{preview}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_later_preview_is_newer_and_numbers_are_not_compared_as_text() {
        let version = |text| Version::parse(text).map(|version| version.0);
        assert!(version("0.1.0.10") > version("0.1.0.9"));
        assert!(version("0.2.0.1") > version("0.1.0.10"));
        assert_eq!(
            Version::from_tag("v0.1.0-preview.2"),
            Version::parse("0.1.0.2")
        );
    }

    #[test]
    fn other_spellings_are_refused() {
        for text in [
            "0.1.0",
            "0.1.0.1.1",
            "0.1.0.01",
            "0.1.0.+1",
            "0.1.0.70000",
            "",
        ] {
            assert_eq!(Version::parse(text), None, "{text}");
        }
        for tag in ["0.1.0-preview.1", "v0.1.0", "v0.1.0-preview.1/../x"] {
            assert_eq!(Version::from_tag(tag), None, "{tag}");
        }
    }
}
