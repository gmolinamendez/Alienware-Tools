//! Answers as GitHub would, from releases given by the test.

use std::io::Write;

use alien_update::{FetchError, PublicKey, Transport};
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};

/// Throwaway keys of the tests. The owner's key is never here.
const TEST_SEED: u8 = 7;

fn signing(seed: u8) -> SigningKey {
    SigningKey::from_bytes(&[seed; 32])
}

pub fn public_hex(seed: u8) -> String {
    hex(signing(seed).verifying_key().as_bytes())
}

pub fn test_key() -> Result<PublicKey, &'static str> {
    PublicKey::from_hex(&public_hex(TEST_SEED)).ok_or("key")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub struct Release {
    pub preview: u32,
    pub draft: bool,
    pub assets: Vec<&'static str>,
    pub setup: Vec<u8>,
    pub manifest: String,
    /// `None` signs the manifest with the test key.
    pub signature: Option<Vec<u8>>,
}

impl Release {
    pub fn signed(preview: u32) -> Self {
        Self::with_setup(preview, format!("setup of {preview}").into_bytes())
    }

    pub fn with_setup(preview: u32, setup: Vec<u8>) -> Self {
        let manifest = format!(
            "{{\"format\":1,\"repository\":\"gmolinamendez/Alienware-Tools\",\
             \"version\":\"0.1.0.{preview}\",\"file\":\"alienware-tools-setup.exe\",\
             \"size\":{},\"sha256\":\"{}\"}}",
            setup.len(),
            hex(&Sha256::digest(&setup))
        );
        Self {
            preview,
            draft: false,
            assets: vec![
                "alienware-tools-setup.exe",
                "alienware-tools-update.json",
                "alienware-tools-update.json.sig",
            ],
            setup,
            manifest,
            signature: None,
        }
    }

    fn listed(&self) -> serde_json::Value {
        let assets: Vec<_> = self
            .assets
            .iter()
            .map(|name| serde_json::json!({ "name": name }))
            .collect();
        serde_json::json!({
            "tag_name": format!("v0.1.0-preview.{}", self.preview),
            "draft": self.draft,
            "body": "What is new",
            "assets": assets,
        })
    }

    fn asset(&self, name: &str) -> Vec<u8> {
        match name {
            "alienware-tools-setup.exe" => self.setup.clone(),
            "alienware-tools-update.json" => self.manifest.clone().into_bytes(),
            _ => self.signature.clone().unwrap_or_else(|| {
                let signature = signing(TEST_SEED).sign(self.manifest.as_bytes());
                signature.to_bytes().to_vec()
            }),
        }
    }
}

pub struct StandIn(Option<Vec<(String, Vec<u8>)>>);

impl StandIn {
    pub fn new(releases: &[Release]) -> Self {
        let repository = "gmolinamendez/Alienware-Tools";
        let list: Vec<_> = releases.iter().map(Release::listed).collect();
        let mut pages = vec![(
            format!("https://api.github.com/repos/{repository}/releases?per_page=30"),
            serde_json::Value::from(list).to_string().into_bytes(),
        )];
        for release in releases {
            for name in &release.assets {
                let tag = format!("v0.1.0-preview.{}", release.preview);
                let url = format!("https://github.com/{repository}/releases/download/{tag}/{name}");
                pages.push((url, release.asset(name)));
            }
        }
        Self(Some(pages))
    }

    pub fn offline() -> Self {
        Self(None)
    }
}

impl Transport for StandIn {
    fn get(&self, url: &str, to: &mut dyn Write) -> Result<(), FetchError> {
        let pages = self
            .0
            .as_ref()
            .ok_or_else(|| FetchError::Network("no connection".to_owned()))?;
        let page = pages.iter().find(|(address, _)| address == url);
        let (_, bytes) = page.ok_or(FetchError::Status(404))?;
        to.write_all(bytes).map_err(FetchError::Store)
    }
}
