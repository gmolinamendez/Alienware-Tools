//! What the app was started with. Anything not understood is refused: a typo
//! in `--data-folder` must not end up on the real settings folder.

use std::ffi::OsString;
use std::fmt;
use std::path::{Component, Path, PathBuf};

use alien_store::Store;

const DATA_FOLDER: &str = "--data-folder";
const HARDWARE: &str = "--hardware";
const TOOLS: &str = "--tools";
/// Starts the helper that leaves manual mode if the app dies or hangs.
pub(crate) const WATCH: &str = "--watch";
const FAN_TOOL: &str = "alienfan-cli.exe";
const LIGHT_TOOL: &str = "alienrgb-cli.exe";

#[derive(Debug, Default, PartialEq)]
pub struct Options {
    /// Holds this run's settings and single-copy lock instead of the user's.
    data_folder: Option<PathBuf>,
    hardware: bool,
    /// Where the vendor tools are, if not next to the app.
    tools: Option<PathBuf>,
    watch: bool,
}

/// The vendor tools the real backend runs.
#[derive(Debug, PartialEq)]
pub struct Tools {
    pub fan: PathBuf,
    pub lights: PathBuf,
}

#[derive(Debug, PartialEq)]
pub enum OptionsError {
    Unknown(OsString),
    NoFolder(&'static str),
    Twice(&'static str),
    NotAbsolute(&'static str, PathBuf),
    TestFolderWithHardware,
    ToolsWithoutHardware,
    /// The app's own folder could not be found, so no tools next to it.
    NoAppFolder,
    MissingTool(PathBuf),
    /// An option of development builds, given to the installed app.
    NotInPackage(&'static str),
}

impl std::error::Error for OptionsError {}

impl fmt::Display for OptionsError {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(option) => write!(
                to,
                "unknown option {option:?}. The options are {DATA_FOLDER} <absolute path>, \
                 {HARDWARE} and {TOOLS} <absolute path>"
            ),
            Self::NoFolder(option) => write!(to, "{option} needs a folder after it"),
            Self::Twice(option) => write!(to, "{option} was given twice"),
            Self::NotAbsolute(option, folder) => write!(
                to,
                "{option} needs an absolute path without \"..\", not \"{}\"",
                folder.display()
            ),
            Self::TestFolderWithHardware => write!(
                to,
                "{DATA_FOLDER} is for test runs and cannot be used with {HARDWARE}"
            ),
            Self::ToolsWithoutHardware => write!(to, "{TOOLS} only goes with {HARDWARE}"),
            Self::NoAppFolder => write!(to, "the app's own folder is unknown, so use {TOOLS}"),
            Self::MissingTool(tool) => write!(to, "{} was not found", tool.display()),
            Self::NotInPackage(option) => {
                write!(to, "{option} is not allowed in the installed app")
            }
        }
    }
}

impl Options {
    /// `arguments` are those after the program's own name.
    pub fn read(arguments: impl IntoIterator<Item = OsString>) -> Result<Self, OptionsError> {
        Self::read_for(arguments, cfg!(feature = "packaged"))
    }

    /// The installed app always uses the real computer, through the tools
    /// beside it. It runs as administrator, so anything that would point it at
    /// other tools or settings is refused: a normal program could pass that.
    pub(crate) fn read_for(
        arguments: impl IntoIterator<Item = OsString>,
        packaged: bool,
    ) -> Result<Self, OptionsError> {
        let mut arguments = arguments.into_iter();
        let mut options = Self {
            hardware: packaged,
            ..Self::default()
        };
        while let Some(argument) = arguments.next() {
            let refused = [DATA_FOLDER, TOOLS];
            if let Some(&option) = refused.iter().find(|&&option| argument == option)
                && packaged
            {
                return Err(OptionsError::NotInPackage(option));
            }
            if argument == WATCH {
                options.watch = true;
            } else if argument == HARDWARE {
                options.hardware = true;
            } else if argument == DATA_FOLDER {
                folder(&mut options.data_folder, DATA_FOLDER, arguments.next())?;
            } else if argument == TOOLS {
                folder(&mut options.tools, TOOLS, arguments.next())?;
            } else {
                return Err(OptionsError::Unknown(argument));
            }
        }
        match (options.hardware, &options.data_folder, &options.tools) {
            (true, Some(_), _) => Err(OptionsError::TestFolderWithHardware),
            (false, _, Some(_)) => Err(OptionsError::ToolsWithoutHardware),
            _ => Ok(options),
        }
    }

    /// The tools to run, if the real backend was asked for. Never searched
    /// for in PATH or the current folder, and never replaced by the mock.
    pub fn tools(&self, app: Option<&Path>) -> Result<Option<Tools>, OptionsError> {
        if !self.hardware {
            return Ok(None);
        }
        let beside_app = app.and_then(Path::parent);
        let folder = self.tools.as_deref().or(beside_app);
        let folder = folder
            .filter(|folder| folder.is_absolute())
            .ok_or(OptionsError::NoAppFolder)?;
        let found = |name: &str| {
            let tool = folder.join(name);
            if tool.is_file() {
                Ok(tool)
            } else {
                Err(OptionsError::MissingTool(tool))
            }
        };
        Ok(Some(Tools {
            fan: found(FAN_TOOL)?,
            lights: found(LIGHT_TOOL)?,
        }))
    }

    /// Whether this process is the helper and not the app.
    pub fn watches(&self) -> bool {
        self.watch
    }

    /// The given data folder, or else the user's. Never the user's if a folder
    /// was given, even one that turns out to be unusable.
    pub fn store(&self) -> Option<Store> {
        match &self.data_folder {
            Some(folder) => Some(Store::new(folder)),
            None => Store::for_current_user(),
        }
    }
}

/// Takes the folder after `option` into `slot`.
fn folder(
    slot: &mut Option<PathBuf>,
    option: &'static str,
    given: Option<OsString>,
) -> Result<(), OptionsError> {
    if slot.is_some() {
        return Err(OptionsError::Twice(option));
    }
    let folder = PathBuf::from(given.ok_or(OptionsError::NoFolder(option))?);
    let steps_back = folder.components().any(|part| part == Component::ParentDir);
    if !folder.is_absolute() || steps_back {
        return Err(OptionsError::NotAbsolute(option, folder));
    }
    *slot = Some(folder);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(arguments: &[&str]) -> Result<Options, OptionsError> {
        Options::read(arguments.iter().map(OsString::from))
    }

    fn folder() -> String {
        std::env::temp_dir()
            .join("alien-data")
            .display()
            .to_string()
    }

    #[test]
    fn a_data_folder_takes_the_place_of_the_users() -> Result<(), OptionsError> {
        let store = read(&[DATA_FOLDER, &folder()])?.store();

        assert_eq!(
            store.map(|store| store.path()),
            Some(PathBuf::from(folder()).join("settings.json"))
        );
        assert_eq!(read(&[])?, Options::default());
        Ok(())
    }

    #[test]
    fn a_folder_that_is_not_plainly_absolute_is_refused() {
        let back = format!("{}\\..\\other", folder());
        for given in ["data", "\\data", "C:data", "", back.as_str()] {
            assert_eq!(
                read(&[DATA_FOLDER, given]),
                Err(OptionsError::NotAbsolute(DATA_FOLDER, given.into())),
                "{given}"
            );
        }
        assert_eq!(
            read(&[DATA_FOLDER]),
            Err(OptionsError::NoFolder(DATA_FOLDER))
        );
        assert_eq!(
            read(&[DATA_FOLDER, &folder(), DATA_FOLDER, &folder()]),
            Err(OptionsError::Twice(DATA_FOLDER))
        );
    }

    #[test]
    fn the_installed_app_uses_the_hardware_and_takes_no_other_folder() {
        let installed =
            |arguments: &[&str]| Options::read_for(arguments.iter().map(OsString::from), true);

        for given in [&[][..], &[HARDWARE]] {
            assert!(installed(given).is_ok_and(|options| options.hardware));
        }
        for option in [TOOLS, DATA_FOLDER] {
            assert_eq!(
                installed(&[option, &folder()]),
                Err(OptionsError::NotInPackage(option))
            );
        }
        // Its tools are those beside it, and missing ones are not replaced.
        let app = PathBuf::from(folder()).join("none").join("app.exe");
        let tools = installed(&[]).and_then(|options| options.tools(Some(&app)));
        let beside = app.with_file_name(FAN_TOOL);
        assert_eq!(tools, Err(OptionsError::MissingTool(beside)));
    }

    #[test]
    fn a_misspelt_option_is_refused() {
        let joined = format!("{DATA_FOLDER}={}", folder());
        for given in ["--data-foler", "--Data-Folder", joined.as_str()] {
            assert_eq!(read(&[given]), Err(OptionsError::Unknown(given.into())));
        }
    }

    #[test]
    fn a_test_folder_never_goes_with_real_hardware() {
        let folder = folder();
        for arguments in [
            [HARDWARE, DATA_FOLDER, folder.as_str()],
            [DATA_FOLDER, folder.as_str(), HARDWARE],
        ] {
            assert_eq!(
                read(&arguments),
                Err(OptionsError::TestFolderWithHardware),
                "{arguments:?}"
            );
        }
    }

    #[test]
    fn tools_are_only_taken_from_a_folder_that_holds_both() -> Result<(), Box<dyn std::error::Error>>
    {
        let name = format!("alien-tools-{}", std::process::id());
        let tools = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&tools)?;
        std::fs::write(tools.join(FAN_TOOL), "")?;
        let app = tools.join("app.exe");
        let given = read(&[HARDWARE, TOOLS, &tools.display().to_string()])?;
        let beside = read(&[HARDWARE])?;

        let missing = Err(OptionsError::MissingTool(tools.join(LIGHT_TOOL)));
        assert_eq!(given.tools(None), missing);
        std::fs::write(tools.join(LIGHT_TOOL), "")?;
        let found = Some(Tools {
            fan: tools.join(FAN_TOOL),
            lights: tools.join(LIGHT_TOOL),
        });
        assert_eq!(given.tools(None)?, found);
        // --tools wins over the folder of the app.
        let elsewhere = tools.join("elsewhere").join("app.exe");
        assert_eq!(given.tools(Some(&elsewhere))?, found);
        assert_eq!(beside.tools(Some(&app))?, found);
        assert_eq!(beside.tools(None), Err(OptionsError::NoAppFolder));
        assert_eq!(
            beside.tools(Some(Path::new("app.exe"))),
            Err(OptionsError::NoAppFolder)
        );
        // Without --hardware nothing is looked for.
        assert_eq!(read(&[])?.tools(Some(&app))?, None);
        std::fs::remove_dir_all(&tools)?;
        Ok(())
    }

    #[test]
    fn a_tools_folder_must_be_absolute_and_goes_with_hardware() {
        assert_eq!(
            read(&[HARDWARE, TOOLS, "tools"]),
            Err(OptionsError::NotAbsolute(TOOLS, "tools".into()))
        );
        assert_eq!(
            read(&[TOOLS, &folder()]),
            Err(OptionsError::ToolsWithoutHardware)
        );
    }
}
