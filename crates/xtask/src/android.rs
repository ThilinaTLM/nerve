//! `xtask android [--release|--package] [--target ABI] [--install]`: builds the
//! Android app and prints where the APK is. `--install` puts it on the connected
//! device or emulator and starts it. `--package` builds the APK of a release:
//! with the licence texts, and unsigned, because only Release: Cut has the key.
//! Needs the Android SDK with an NDK, JDK 21
//! (another may run Gradle) and `rustup target add aarch64-linux-android x86_64-linux-android`.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::js::{VERSION, copy_file};
use crate::licenses::write_licenses;
use crate::run::{cargo, repository_root, run};

const USAGE: &str = "usage: xtask android [--release|--package] [--target arm64-v8a|x86_64] \
    [--install]";
const LIBRARY: &str = "libnerve_android.so";
const APP: &str = "dev.nerve.android";
/// The oldest Android the app runs on (`minSdk`).
const API: u32 = 26;
const JAVA_NOTICES: &str = "Java libraries in this app, under the Apache License 2.0 (see LICENSE):

AndroidX (Core, Core SplashScreen, Fragment and what they need), The Android Open Source Project
Kotlin standard library and coroutines, JetBrains s.r.o. and contributors
ZXing Android Embedded, ZXing authors, Journey Mobile
ZXing core, ZXing authors
rustls-platform-verifier, its authors (also under the MIT licence)
";

pub fn run_android(args: &[String]) -> Result<(), String> {
    let (mut release, mut package_only, mut install) = (false, false, false);
    let mut abi = "arm64-v8a";
    let mut args = args.iter().map(String::as_str);
    while let Some(arg) = args.next() {
        match arg {
            "--release" => release = true,
            "--package" => package_only = true,
            "--install" => install = true,
            "--target" => abi = args.next().ok_or(USAGE)?,
            _ => return Err(USAGE.into()),
        }
    }
    if package_only && install {
        return Err("Android refuses an unsigned app; use --release --install".into());
    }
    let release = release || package_only;
    let triple = match abi {
        "arm64-v8a" => "aarch64-linux-android",
        "x86_64" => "x86_64-linux-android",
        _ => return Err(USAGE.into()),
    };
    let root = repository_root();
    let sdk = sdk()?;
    let profile = if release { "release" } else { "web-dev" };
    run(library_build(&sdk, triple, profile)?)?;

    let target = target_dir(&root);
    let libs = target.join("android/libs");
    // Only the architecture of this build goes into the APK.
    let _ = fs::remove_dir_all(&libs);
    fs::create_dir_all(libs.join(abi)).map_err(|e| e.to_string())?;
    // The symbols stay in the build's own file, for reading a backtrace.
    let mut strip = Command::new(tools(&sdk)?.join("llvm-strip"));
    strip
        .arg("-o")
        .arg(libs.join(abi).join(LIBRARY))
        .arg(target.join(triple).join(profile).join(LIBRARY));
    run(strip)?;

    let metadata = metadata()?;
    let project = root.join("crates/nerve-android/gradle");
    let (task, apk) = match (release, package_only) {
        (false, _) => (":app:assembleDebug", "debug/app-debug.apk"),
        (true, false) => (":app:assembleRelease", "release/app-release.apk"),
        (true, true) => (":app:assembleRelease", "release/app-release-unsigned.apk"),
    };
    let apk = project.join("app/build/outputs/apk").join(apk);
    let notices = target.join("android/notices");
    let _ = fs::remove_dir_all(&notices);
    fs::create_dir_all(&notices).map_err(|e| e.to_string())?;
    if package_only {
        write_notices(&root, &notices)?;
    }
    // Gradle updates an APK in place, which leaves the size of the old library.
    let _ = fs::remove_file(&apk);
    let mut gradle = Command::new(project.join(if cfg!(windows) {
        "gradlew.bat"
    } else {
        "gradlew"
    }));
    gradle
        .current_dir(&project)
        .env("ANDROID_HOME", &sdk)
        .args(["--quiet", task])
        .arg(property("nerve.version", VERSION))
        .arg(property("nerve.versionCode", version_code(VERSION)?))
        .arg(property("nerve.notices", notices.display()))
        .arg(property("nerve.unsigned", package_only))
        .arg(property("nerve.libs", libs.display()))
        .arg(property(
            "nerve.gpuiMobile",
            package(&metadata, "gpui-mobile")?.folder.display(),
        ))
        .arg(property(
            "nerve.verifier",
            package(&metadata, "rustls-platform-verifier-android")?.version,
        ));
    run(gradle)?;
    println!("Android app: {}", apk.display());
    if install {
        let adb = sdk.join("platform-tools/adb");
        let mut put = Command::new(&adb);
        run({
            put.args(["install", "-r"]).arg(&apk);
            put
        })?;
        let mut start = Command::new(&adb);
        run({
            start.args(["shell", "am", "start", "-n"]);
            start.arg(format!("{APP}/.NerveActivity"));
            start
        })?;
    }
    Ok(())
}

/// Android installs only an app with a higher number over an older one.
fn version_code(version: &str) -> Result<u32, String> {
    let parts: Option<Vec<u32>> = version.split('.').map(|part| part.parse().ok()).collect();
    match parts.as_deref() {
        Some(&[major, minor, patch]) if major < 2000 && minor < 1000 && patch < 1000 => {
            Ok(major * 1_000_000 + minor * 1000 + patch)
        }
        _ => Err(format!("no Android version code for {version}")),
    }
}

/// The licence texts of what the app contains, as assets of the APK.
fn write_notices(root: &Path, folder: &Path) -> Result<(), String> {
    for file in ["LICENSE", "NOTICE"] {
        copy_file(&root.join(file), &folder.join(file))?;
    }
    write_licenses("nerve-android", false, folder)?;
    fs::write(folder.join("THIRD_PARTY_LICENSES_JAVA.txt"), JAVA_NOTICES).map_err(|e| e.to_string())
}

fn property(name: &str, value: impl std::fmt::Display) -> String {
    format!("-P{name}={value}")
}

fn target_dir(root: &Path) -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), PathBuf::from)
}

fn sdk() -> Result<PathBuf, String> {
    let named = std::env::var_os("ANDROID_HOME").map(PathBuf::from);
    let usual = std::env::home_dir().map(|home| home.join("Android/Sdk"));
    named
        .into_iter()
        .chain(usual)
        .find(|sdk| sdk.is_dir())
        .ok_or_else(|| "no Android SDK: set ANDROID_HOME".into())
}

/// The newest installed NDK.
fn ndk(sdk: &Path) -> Result<PathBuf, String> {
    let version = |path: &PathBuf| -> Vec<u32> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        name.split('.').filter_map(|n| n.parse().ok()).collect()
    };
    fs::read_dir(sdk.join("ndk"))
        .map_err(|_| "no NDK: install one with Android's sdkmanager".to_string())?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .max_by_key(version)
        .ok_or_else(|| "no NDK: install one with Android's sdkmanager".into())
}

/// The NDK's compilers and binary tools.
fn tools(sdk: &Path) -> Result<PathBuf, String> {
    let host = match std::env::consts::OS {
        "macos" => "darwin-x86_64",
        "windows" => "windows-x86_64",
        _ => "linux-x86_64",
    };
    let prebuilt = ndk(sdk)?.join("toolchains/llvm/prebuilt");
    Ok(prebuilt.join(host).join("bin"))
}

fn library_build(sdk: &Path, triple: &str, profile: &str) -> Result<Command, String> {
    let ndk = ndk(sdk)?;
    let bin = tools(sdk)?;
    let clang = bin.join(format!("{triple}{API}-clang"));
    let name = triple.replace('-', "_");
    let mut build = cargo(["build", "-p", "nerve-android", "--lib", "--target", triple]);
    build
        .args(["--profile", profile])
        .env(format!("CC_{name}"), &clang)
        .env(
            format!("CXX_{name}"),
            bin.join(format!("{triple}{API}-clang++")),
        )
        .env(format!("AR_{name}"), bin.join("llvm-ar"))
        .env(
            format!("CARGO_TARGET_{}_LINKER", name.to_uppercase()),
            &clang,
        )
        // Android 15 devices may use pages of 16 KB.
        .env(
            format!("CARGO_TARGET_{}_RUSTFLAGS", name.to_uppercase()),
            OsString::from("-Clink-arg=-Wl,-z,max-page-size=16384"),
        )
        .env("ANDROID_NDK_ROOT", &ndk)
        .env("ANDROID_NDK_HOME", &ndk);
    Ok(build)
}

struct Package {
    folder: PathBuf,
    version: String,
}

fn metadata() -> Result<serde_json::Value, String> {
    let output = cargo(["metadata", "--format-version", "1", "--locked"])
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())
}

/// Where Cargo keeps a dependency, and its version.
fn package(metadata: &serde_json::Value, name: &str) -> Result<Package, String> {
    let found = metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|package| package["name"] == name)
        .ok_or_else(|| format!("{name} is not a dependency"))?;
    let text = |field: &str| found[field].as_str().unwrap_or_default().to_string();
    let manifest = PathBuf::from(text("manifest_path"));
    Ok(Package {
        folder: manifest.parent().unwrap_or(&manifest).to_owned(),
        version: text("version"),
    })
}

#[cfg(test)]
#[path = "tests/android.rs"]
mod tests;
