//! Embeds the icon and the version in `ruta.exe` when the target is Windows. Explorer, the
//! taskbar and the Start menu shortcut show the icon, and GPUI loads it as the window icon. The
//! file properties and Task Manager show the version and the name. A macOS release build links
//! its binary without exported symbols. Other targets get nothing.

use std::env;
use std::fs;
use std::path::Path;

const ICON: &str = "windows/icon.ico";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={ICON}");
    let target_os = env::var("CARGO_CFG_TARGET_OS");
    // A Mac executable exports every global function by default, and nothing in Ruta, GPUI or
    // the system looks one up (speed ticket 13). Without the exports the Apple Silicon app is
    // 1.7 MB smaller and its download 0.3 MB (docs/performance.md, Size). Stable Cargo takes no
    // link argument in `[profile.release]`, so the setting is here. It reaches the `ruta`
    // binary only, not the test binaries.
    if target_os.as_deref() == Ok("macos") && env::var("PROFILE").as_deref() == Ok("release") {
        println!("cargo:rustc-link-arg-bins=-Wl,-no_exported_symbols");
    }
    if target_os.as_deref() != Ok("windows") {
        return;
    }
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").expect("cargo sets CARGO_MANIFEST_DIR");
    let out_dir = env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let icon = Path::new(&manifest_dir).join(ICON);
    let script = Path::new(&out_dir).join("ruta.rc");
    let version = env::var("CARGO_PKG_VERSION").expect("cargo sets CARGO_PKG_VERSION");
    let numbers = ["MAJOR", "MINOR", "PATCH"]
        .map(|part| env::var(format!("CARGO_PKG_VERSION_{part}")).expect("cargo sets it"));
    fs::write(&script, resource_script(&icon, &version, &numbers))
        .expect("the build writes the resource script to OUT_DIR");
    embed_resource::compile(&script, embed_resource::NONE)
        .manifest_required()
        .expect("the resource compiler builds the icon and the version");
}

/// The resource script. GPUI loads the window icon by the ID 1, and Explorer shows the icon
/// with the lowest ID. The script names its constants by value, because it includes no
/// Windows SDK header: `0x40004` is `VOS_NT_WINDOWS32` and `0x1` is `VFT_APP`.
fn resource_script(icon: &Path, version: &str, numbers: &[String; 3]) -> String {
    let [major, minor, patch] = numbers;
    let icon = icon.display().to_string().replace('\\', "\\\\");
    format!(
        r#"1 ICON "{icon}"

1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "FileDescription", "Ruta"
            VALUE "ProductName", "Ruta"
            VALUE "FileVersion", "{version}"
            VALUE "ProductVersion", "{version}"
            VALUE "InternalName", "ruta"
            VALUE "OriginalFilename", "ruta.exe"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#
    )
}
