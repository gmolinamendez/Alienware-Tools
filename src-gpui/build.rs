//! Gives the release package its icon and version details. Other builds get
//! nothing. The administrator manifest is set by `scripts/package/package.ps1`,
//! because the GUI library embeds a manifest of its own that cannot be
//! switched off.

use std::env;
use std::error::Error;
use std::fs;
use std::path::PathBuf;

const NAME: &str = "Alienware Tools (preview)";
/// Windows shows this in its prompt for administrator rights.
const DESCRIPTION: &str = "Alienware Tools (preview) - unofficial, not from Dell";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=resources/app.ico");
    if env::var_os("CARGO_FEATURE_PACKAGED").is_none() {
        return Ok(());
    }
    let version = env::var("CARGO_PKG_VERSION")?;
    let numbers = version.split('.').collect::<Vec<_>>().join(",");
    let icon = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?).join("resources/app.ico");
    // A resource script reads a backslash as an escape.
    let icon = icon.display().to_string().replace('\\', "/");
    let script = format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
{{
    BLOCK "StringFileInfo"
    {{
        BLOCK "040904b0"
        {{
            VALUE "CompanyName", "Unofficial project, not from Dell"
            VALUE "FileDescription", "{DESCRIPTION}"
            VALUE "ProductName", "{NAME}"
            VALUE "ProductVersion", "{version}"
            VALUE "LegalCopyright", "MIT License"
        }}
    }}
    BLOCK "VarFileInfo"
    {{
        VALUE "Translation", 0x409, 1200
    }}
}}
"#
    );
    let path = PathBuf::from(env::var("OUT_DIR")?).join("app.rc");
    fs::write(&path, script)?;
    embed_resource::compile(&path, embed_resource::NONE).manifest_required()?;
    Ok(())
}
