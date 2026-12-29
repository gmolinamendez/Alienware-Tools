//! Keeps the old CPU boost values in the app's data folder, beside the
//! settings, so that a crash does not lose them.

use std::sync::Arc;

use alien_backend::{BackendError, BoostKeeper};
use alien_core::BoostRecord;
use alien_store::Store;

use super::control::Driver;

struct Keeper(Option<Store>);

impl BoostKeeper for Keeper {
    fn load(&self) -> Option<BoostRecord> {
        self.0.as_ref()?.load_boost_record()
    }

    /// Without a data folder nothing can be kept, so nothing is written.
    fn save(&self, record: &BoostRecord) -> Result<(), BackendError> {
        let saved = self.0.as_ref().map(|store| store.save_boost_record(record));
        match saved {
            Some(Ok(())) => Ok(()),
            _ => Err(BackendError::NotRecorded),
        }
    }

    fn delete(&self) {
        // A record left behind no longer matches the values, so it is unused.
        if let Some(store) = &self.0 {
            let _ = store.delete_boost_record();
        }
    }
}

pub(super) fn keep(driver: &Driver, store: Option<Store>) {
    if let Some(control) = driver.cooling() {
        control.keep_boost_record(Arc::new(Keeper(store)));
    }
}
