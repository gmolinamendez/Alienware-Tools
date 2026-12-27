//! What is shown and offered when the settings cannot be used or saved.

use std::os::windows::fs::OpenOptionsExt;
use std::process::Command;

use alien_store::LoadError;

use super::config::{change_and_save, changed, passes};
use super::*;
use crate::service::banner::{Action, contents};

fn offered(cx: &mut TestAppContext) -> Option<(String, Option<Action>)> {
    cx.update(|cx| contents(state(cx).read(cx).config()))
}

#[gpui_kit::test]
fn without_a_store_there_is_nothing_to_try_again(cx: &mut TestAppContext) {
    start(None, cx);

    let shown = offered(cx);

    assert!(matches!(shown, Some((_, None))));
}

#[gpui_kit::test]
fn a_file_that_cannot_be_moved_is_reported(cx: &mut TestAppContext) {
    passes(cannot_be_moved_case(cx));
}

fn cannot_be_moved_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let folder = Folder::new()?;
    let file = folder.store().path();
    std::fs::write(&file, "not a settings file")?;
    start(Some(folder.store()), cx);
    // Shared for reading only, so it cannot be renamed.
    let held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0x1)
        .open(&file)?;

    cx.update(|cx| send(Request::KeepOldAndStartNew, cx));
    cx.run_until_parked();

    let (message, action) = offered(cx).ok_or("no banner")?;
    assert!(message.starts_with("The old file could not be moved"));
    assert!(message.len() < 100);
    assert_eq!(action, Some(Action::KeepOld));
    drop(held);
    Ok(())
}

#[gpui_kit::test]
fn a_refused_folder_leaves_the_defaults_and_is_never_written(cx: &mut TestAppContext) {
    passes(refused_folder_case(cx));
}

fn refused_folder_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let folder = Folder::new()?;
    let target = folder.0.join("target");
    let app = folder.0.join("app");
    std::fs::create_dir(&target)?;
    let made = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .args([&app, &target])
        .output()?;
    assert!(made.status.success());
    start(Some(Store::new(&app)), cx);

    cx.update(|cx| {
        let service = state(cx);
        let config = service.read(cx).config();
        assert_eq!(config.config(), &AppConfig::default());
        let problem = config.load_problem().map(|problem| &**problem);
        assert!(matches!(problem, Some(LoadError::Folder(_))));
        assert!(!config.can_keep_old());
    });
    change_and_save(3, cx);
    cx.update(|cx| send(Request::KeepOldAndStartNew, cx));
    pass(Duration::from_secs(2), cx);

    assert_eq!(changed(3).settings.lighting.dim_level, 3);
    assert_eq!(std::fs::read_dir(&target)?.count(), 0);
    Ok(())
}
