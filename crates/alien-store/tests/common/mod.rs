//! A store in its own temporary folder. Never the real app data folder.

// Each test file uses its own part of this.
#![allow(dead_code)]

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use alien_store::Store;
pub type TestResult = Result<(), Box<dyn std::error::Error>>;

pub struct Folder {
    pub path: PathBuf,
    pub store: Store,
}

impl Folder {
    pub fn new() -> std::io::Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("alien-store-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        // Left by an earlier run with the same process id.
        if path.exists() {
            fs::remove_dir_all(&path)?;
        }
        fs::create_dir_all(&path)?;
        let store = Store::new(&path);
        Ok(Self { path, store })
    }

    pub fn write(&self, text: &str) -> std::io::Result<()> {
        fs::write(self.store.path(), text)
    }

    pub fn text(&self) -> std::io::Result<String> {
        fs::read_to_string(self.store.path())
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // A leftover temporary folder is harmless.
        let _ = fs::remove_dir_all(&self.path);
    }
}
