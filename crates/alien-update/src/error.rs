use std::io;

use crate::FetchError;

#[derive(Debug, thiserror::Error)]
pub enum UpdateError {
    #[error(transparent)]
    Fetch(#[from] FetchError),
    #[error("the list of releases could not be read")]
    ReleaseList,
    #[error("the update is not signed by the owner of this program")]
    Signature,
    #[error("the signed description of the update does not fit its release")]
    Manifest,
    #[error("the downloaded file is not the signed one")]
    Damaged,
    #[error("the download folder cannot be trusted: {0}")]
    Folder(#[from] alien_store::FolderError),
    #[error("the update could not be stored: {0}")]
    File(#[from] io::Error),
}
