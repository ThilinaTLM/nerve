//! Tells Windows and macOS what the program is: `nerve-gpui.exe` gets its icon
//! and version information, the Mac binary the `Info.plist` that an app bundle
//! would have. Nothing to do on other targets.

use std::error::Error;
use std::path::{Path, PathBuf};

const ICON: &str = "../../assets/app-icon/256x256.png";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed={ICON}");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").ok_or("OUT_DIR is not set")?);
    match std::env::var("CARGO_CFG_TARGET_OS")?.as_str() {
        "windows" => windows(&out),
        "macos" => macos(&out),
        _ => Ok(()),
    }
}

/// Puts the property list where macOS looks for it in a program without a
/// bundle. It has no `CFBundleIdentifier` on purpose: GPUI would take the
/// program for a bundle and ask for notifications, which macOS then refuses
/// with an exception.
fn macos(out: &Path) -> Result<(), Box<dyn Error>> {
    let version = std::env::var("CARGO_PKG_VERSION")?;
    let file = out.join("Info.plist");
    std::fs::write(
        &file,
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>Nerve</string>
  <key>CFBundleDisplayName</key>
  <string>Nerve</string>
  <key>CFBundleShortVersionString</key>
  <string>{version}</string>
  <key>NSHighResolutionCapable</key>
  <true/>
  <key>NSMicrophoneUsageDescription</key>
  <string>Nerve records your voice while you dictate a message.</string>
</dict>
</plist>
"#
        ),
    )?;
    for arg in ["-sectcreate", "__TEXT", "__info_plist"] {
        println!("cargo::rustc-link-arg-bins=-Wl,{arg}");
    }
    println!("cargo::rustc-link-arg-bins=-Wl,{}", file.display());
    Ok(())
}

fn windows(out: &Path) -> Result<(), Box<dyn Error>> {
    let icon = out.join("nerve.ico");
    std::fs::write(&icon, icon_file(&std::fs::read(ICON)?)?)?;
    let script = out.join("nerve.rc");
    std::fs::write(&script, resource_script(&icon)?)?;
    // No manifest here: GPUI's is linked already, and there may be only one.
    embed_resource::compile(&script, embed_resource::NONE).manifest_required()?;
    Ok(())
}

/// An `.ico` with one image, stored as the PNG it is (Windows Vista and later).
fn icon_file(png: &[u8]) -> Result<Vec<u8>, Box<dyn Error>> {
    // ICONDIR: reserved, type 1 (icon), one image. Then its ICONDIRENTRY:
    // width and height (0 means 256), no palette, reserved, one plane, 32 bits.
    let mut ico = vec![0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 1, 0, 32, 0];
    ico.extend(u32::try_from(png.len())?.to_le_bytes());
    // Where the image starts: after these 22 bytes.
    ico.extend(22u32.to_le_bytes());
    ico.extend(png);
    Ok(ico)
}

/// Icon 1 is the one GPUI loads for its windows and Explorer shows first. The
/// numbers are `VOS_NT_WINDOWS32`, `VFT_APP` and US English in Unicode, spelt
/// out so that no SDK header is needed.
fn resource_script(icon: &Path) -> Result<String, Box<dyn Error>> {
    // In a resource script a backslash starts an escape.
    let icon = icon
        .to_str()
        .ok_or("OUT_DIR is not UTF-8")?
        .replace('\\', "/");
    let version = std::env::var("CARGO_PKG_VERSION")?;
    let number = |name: &str| std::env::var(format!("CARGO_PKG_VERSION_{name}"));
    let numbers = format!(
        "{},{},{},0",
        number("MAJOR")?,
        number("MINOR")?,
        number("PATCH")?
    );
    Ok(format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "FileDescription", "Nerve"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "nerve-gpui"
      VALUE "OriginalFilename", "nerve-gpui.exe"
      VALUE "ProductName", "Nerve"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0409, 1200
  END
END
"#
    ))
}
