//! Finds a newer preview of this program and downloads its setup program.
//!
//! The app runs as administrator and starts what is downloaded here, so
//! nothing is trusted because of where it came from. A release counts only
//! with a manifest signed by the owner's key, and the file that is started is
//! the one the manifest describes.

mod check;
mod download;
mod error;
mod github;
mod key;
mod manifest;
mod releases;
mod transport;
mod version;

pub use check::{Update, check};
pub use download::{ReadySetup, download, remove_downloads};
pub use error::UpdateError;
pub use github::GitHub;
pub use key::PublicKey;
pub use transport::{FetchError, Transport};
pub use version::Version;

/// The only repository updates come from. Never the one it is forked from.
const REPOSITORY: &str = "gmolinamendez/Alienware-Tools";
/// The names of the release files. They are never taken from the release.
const SETUP_FILE: &str = "alienware-tools-setup.exe";
const MANIFEST_FILE: &str = "alienware-tools-update.json";
const SIGNATURE_FILE: &str = "alienware-tools-update.json.sig";
