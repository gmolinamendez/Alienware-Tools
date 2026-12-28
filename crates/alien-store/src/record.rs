//! The CPU boost values from before the app changed them, in a file of their
//! own beside the settings, read and written the same way.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;

use alien_core::{BoostChange, BoostRecord};
use serde::{Deserialize, Serialize};

use crate::folder::{pin_folder, refuse_links};
use crate::{MAX_FILE_BYTES, SaveError, Store, one_writer};

const RECORD_FILE: &str = "cpu-boost.json";
const VERSION: u64 = 1;
/// The highest boost mode code Windows defines.
const HIGHEST_CODE: u32 = 6;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RecordFile {
    version: u64,
    plans: BTreeMap<String, PlanFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanFile {
    plugged_in: Option<ChangeFile>,
    on_battery: Option<ChangeFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChangeFile {
    original: u32,
    written: BTreeSet<u32>,
}

impl ChangeFile {
    fn checked(self) -> Option<BoostChange> {
        let known = |code: &u32| *code <= HIGHEST_CODE;
        let usable = known(&self.original) && self.written.iter().all(known);
        usable.then_some(BoostChange {
            original: self.original,
            written: self.written,
        })
    }
}

impl From<&BoostChange> for ChangeFile {
    fn from(change: &BoostChange) -> Self {
        Self {
            original: change.original,
            written: change.written.clone(),
        }
    }
}

fn decode(bytes: &[u8]) -> Option<BoostRecord> {
    let file: RecordFile = serde_json::from_slice(bytes).ok()?;
    (file.version == VERSION).then_some(())?;
    let plan = |(plan, slots): (String, PlanFile)| {
        let slot = |change: Option<ChangeFile>| change.and_then(ChangeFile::checked);
        (plan, [slot(slots.plugged_in), slot(slots.on_battery)])
    };
    Some(file.plans.into_iter().map(plan).collect())
}

impl Store {
    /// `None` if there is no record, or it is damaged or cannot be read: it
    /// then counts as none.
    pub fn load_boost_record(&self) -> Option<BoostRecord> {
        decode(&self.read_file(RECORD_FILE).ok()??)
    }

    pub fn save_boost_record(&self, record: &BoostRecord) -> Result<(), SaveError> {
        let plan = |(plan, [plugged_in, on_battery]): (&String, &[Option<BoostChange>; 2])| {
            let slots = PlanFile {
                plugged_in: plugged_in.as_ref().map(ChangeFile::from),
                on_battery: on_battery.as_ref().map(ChangeFile::from),
            };
            (plan.clone(), slots)
        };
        let file = RecordFile {
            version: VERSION,
            plans: record.iter().map(plan).collect(),
        };
        let bytes =
            serde_json::to_vec_pretty(&file).map_err(|error| SaveError::Write(error.into()))?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err(SaveError::TooLarge);
        }
        let _writer = one_writer();
        let _pin = pin_folder(&self.folder)?;
        self.replace_file(RECORD_FILE, &bytes)
    }

    pub fn delete_boost_record(&self) -> io::Result<()> {
        let _writer = one_writer();
        let _pin = pin_folder(&self.folder).map_err(io::Error::other)?;
        let path = self.folder.join(RECORD_FILE);
        refuse_links(&path).map_err(io::Error::other)?;
        match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}
