//! The CPU boost record beside the settings.

mod common;

use std::collections::BTreeSet;
use std::fs;

use alien_core::{BoostChange, BoostRecord};
use common::{Folder, TestResult};

fn record(original: u32) -> BoostRecord {
    let change = BoostChange {
        original,
        written: BTreeSet::from([0, 2]),
    };
    let plan = "381b4222-f694-41f0-9685-ff5bb260df2e".to_owned();
    BoostRecord::from([(plan, [Some(change), None])])
}

#[test]
fn a_saved_record_loads_until_it_is_deleted() -> TestResult {
    let folder = Folder::new()?;
    let store = &folder.store;

    store.save_boost_record(&record(5))?;
    assert_eq!(store.load_boost_record(), Some(record(5)));

    store.delete_boost_record()?;
    store.delete_boost_record()?;
    assert_eq!(store.load_boost_record(), None);
    Ok(())
}

#[test]
fn a_damaged_record_counts_as_none_and_is_replaced() -> TestResult {
    let folder = Folder::new()?;
    let store = &folder.store;
    let path = store.path().with_file_name("cpu-boost.json");
    fs::write(&path, "{ not a record")?;

    assert_eq!(store.load_boost_record(), None);
    store.save_boost_record(&record(2))?;
    assert_eq!(store.load_boost_record(), Some(record(2)));
    Ok(())
}

#[test]
fn a_code_windows_does_not_define_is_not_taken_from_the_file() -> TestResult {
    let folder = Folder::new()?;
    let store = &folder.store;

    store.save_boost_record(&record(99))?;

    let loaded = store.load_boost_record().unwrap_or_default();
    assert!(
        loaded
            .values()
            .all(|slots| slots.iter().all(Option::is_none))
    );
    Ok(())
}
