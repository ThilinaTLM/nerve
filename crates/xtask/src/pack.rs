//! `xtask pack`: the npm tarballs of a release. It builds nothing: it takes the
//! binaries and folders it is given, so that each platform builds its own and
//! one machine packs.
//!
//! `xtask pack server|gpui|web --triple T --bin FILE [--assets DIR]
//! [--web-dist DIR]` packs a platform package, `xtask pack launchers` the
//! `npx` entry points; `--out DIR` is `target/npm` unless given. With
//! `--licenses DIR`, packages of the same program share its licence texts.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::js::{VERSION, copy_file, copy_tree, write_manifest};
use crate::licenses::{copy_licenses, write_licenses};
use crate::run::{command, repository_root, run};

const USAGE: &str = "usage: xtask pack server|gpui|web --triple TRIPLE --bin FILE \
    [--assets DIR] [--web-dist DIR] [--out DIR]
    [--licenses DIR | --without-licenses]
       xtask pack launchers [--out DIR]";

/// The released platforms, as the packages name them.
pub const TRIPLES: [&str; 6] = [
    "linux-x64-gnu",
    "linux-arm64-gnu",
    "darwin-x64",
    "darwin-arm64",
    "win32-x64-msvc",
    "win32-arm64-msvc",
];
pub const WEB_TRIPLES: [&str; 2] = ["linux-x64", "linux-arm64"];
/// The packages people start with `npx`.
pub const LAUNCHERS: [&str; 3] = ["desktop", "server", "web"];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Server,
    Gpui,
    Web,
}

#[derive(Default)]
struct Inputs {
    triple: Option<String>,
    bin: Option<PathBuf>,
    assets: Option<PathBuf>,
    web_dist: Option<PathBuf>,
    out: Option<PathBuf>,
    licenses: Option<PathBuf>,
    without_licenses: bool,
}

pub fn run_pack(args: &[String]) -> Result<(), String> {
    let (what, rest) = args.split_first().ok_or(USAGE)?;
    let mut inputs = Inputs::default();
    let mut rest = rest.iter();
    while let Some(arg) = rest.next() {
        let mut value = || rest.next().cloned().ok_or(USAGE.to_owned());
        match arg.as_str() {
            "--triple" => inputs.triple = Some(value()?),
            "--bin" => inputs.bin = Some(value()?.into()),
            "--assets" => inputs.assets = Some(value()?.into()),
            "--web-dist" => inputs.web_dist = Some(value()?.into()),
            "--out" => inputs.out = Some(value()?.into()),
            "--licenses" => inputs.licenses = Some(value()?.into()),
            "--without-licenses" => inputs.without_licenses = true,
            _ => return Err(USAGE.to_owned()),
        }
    }
    let out = inputs
        .out
        .clone()
        .unwrap_or_else(|| repository_root().join("target/npm"));
    let out = std::path::absolute(out).map_err(|e| e.to_string())?;
    fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let kind = match what.as_str() {
        "launchers" => {
            for entry in LAUNCHERS {
                launcher(entry, &out)?;
            }
            return Ok(());
        }
        "server" => Kind::Server,
        "gpui" => Kind::Gpui,
        "web" => Kind::Web,
        _ => return Err(USAGE.to_owned()),
    };
    platform(kind, &inputs, &out)
}

/// `xtask verify-packages [DIR]`: installs the packed tarballs from a registry
/// on this machine and checks that this platform's ones work.
pub fn run_verify(args: &[String]) -> Result<(), String> {
    let folder = match args {
        [] => repository_root().join("target/npm"),
        [folder] => std::path::absolute(folder).map_err(|e| e.to_string())?,
        _ => return Err("usage: xtask verify-packages [DIR]".to_owned()),
    };
    let mut verify = command("node");
    verify
        .arg(repository_root().join("packages/launcher/verify.mjs"))
        .arg(folder);
    run(verify)
}

/// What npm needs to install a platform package on its platform only.
fn platform_manifest(kind: Kind, triple: &str) -> Result<Value, String> {
    let known: &[&str] = if kind == Kind::Web {
        &WEB_TRIPLES
    } else {
        &TRIPLES
    };
    if !known.contains(&triple) {
        return Err(format!("unknown platform `{triple}`: {}", known.join(", ")));
    }
    let mut parts = triple.split('-');
    let os = parts.next().unwrap_or_default();
    let arch = parts.next().unwrap_or_default();
    let (name, description) = match kind {
        Kind::Server => ("server", "The Nerve server"),
        Kind::Gpui => ("gpui", "The Nerve desktop client"),
        Kind::Web => ("web", "The Nerve browser client server"),
    };
    let mut manifest = manifest(&format!("@nervekit/{name}-{triple}"), description);
    manifest["os"] = json!([os]);
    manifest["cpu"] = json!([arch]);
    // The static browser server runs on any Linux.
    if os == "linux" && kind != Kind::Web {
        manifest["libc"] = json!(["glibc"]);
    }
    Ok(manifest)
}

fn manifest(name: &str, description: &str) -> Value {
    json!({
        "name": name,
        "version": VERSION,
        "description": description,
        "license": "Apache-2.0",
        "homepage": "https://github.com/ThilinaTLM/nerve#readme",
        "repository": { "type": "git", "url": "git+https://github.com/ThilinaTLM/nerve.git" },
        "publishConfig": { "access": "public" },
    })
}

fn platform(kind: Kind, inputs: &Inputs, out: &Path) -> Result<(), String> {
    let triple = inputs.triple.as_deref().ok_or(USAGE)?;
    let bin = inputs.bin.as_deref().ok_or(USAGE)?;
    let manifest = platform_manifest(kind, triple)?;
    let folder = staging(out, &manifest)?;
    let exe = if triple.starts_with("win32") {
        ".exe"
    } else {
        ""
    };
    let program = match kind {
        Kind::Server => "nerve-server",
        Kind::Gpui => "nerve-gpui",
        Kind::Web => "nerve-web-serve",
    };
    let target = folder.join(format!("{program}{exe}"));
    copy_file(bin, &target)?;
    executable(&target)?;
    if kind == Kind::Server {
        let assets = inputs.assets.clone().unwrap_or_else(crate::js::assets_dir);
        if !assets.join("manifest.json").is_file() {
            return Err(format!(
                "{} is not staged; run `cargo xtask js build`",
                assets.display()
            ));
        }
        copy_tree(&assets, &folder)?;
        if let Some(web) = &inputs.web_dist {
            copy_tree(web, &folder.join("web"))?;
        }
    }
    if !inputs.without_licenses {
        let package = match kind {
            Kind::Server => "nerve-server",
            Kind::Gpui => "nerve-desktop",
            Kind::Web => "nerve-web-serve",
        };
        let javascript = kind == Kind::Server;
        match &inputs.licenses {
            Some(kept) => {
                // The tools run at the repository root, not here.
                let kept = std::path::absolute(kept).map_err(|e| e.to_string())?;
                copy_licenses(package, javascript, &kept, &folder)?;
            }
            None => write_licenses(package, javascript, &folder)?,
        }
    }
    // Last, so that it lists everything.
    if kind == Kind::Server {
        write_manifest(&folder)?;
    }
    npm_pack(&folder, manifest, out)
}

fn launcher(entry: &str, out: &Path) -> Result<(), String> {
    let mut manifest = manifest(
        &format!("@nervekit/{entry}"),
        match entry {
            "desktop" => "Nerve, the desktop app",
            "server" => "The Nerve server, without a desktop app",
            _ => "Nerve in your browser",
        },
    );
    manifest["type"] = json!("module");
    manifest["engines"] = json!({ "node": ">=24.0.0" });
    let mut bin = serde_json::Map::new();
    bin.insert(format!("nerve-{entry}"), json!(format!("{entry}.js")));
    manifest["bin"] = Value::Object(bin);
    manifest["optionalDependencies"] = Value::Object(
        launcher_dependencies(entry)
            .into_iter()
            .map(|name| (name, json!(VERSION)))
            .collect(),
    );
    let folder = staging(out, &manifest)?;
    for file in ["launch.js", "platform.js", &format!("{entry}.js")] {
        copy_file(
            &repository_root().join("packages/launcher").join(file),
            &folder.join(file),
        )?;
    }
    executable(&folder.join(format!("{entry}.js")))?;
    npm_pack(&folder, manifest, out)
}

fn launcher_dependencies(entry: &str) -> Vec<String> {
    let mut names = Vec::new();
    for triple in TRIPLES {
        // The browser client's program is shipped for Linux only.
        if entry != "web" || triple.starts_with("linux") {
            names.push(format!("@nervekit/server-{triple}"));
        }
        if entry == "desktop" {
            names.push(format!("@nervekit/gpui-{triple}"));
        }
    }
    if entry == "web" {
        names.extend(WEB_TRIPLES.map(|triple| format!("@nervekit/web-{triple}")));
    }
    names
}

/// An empty folder to lay the package out in.
fn staging(out: &Path, manifest: &Value) -> Result<PathBuf, String> {
    let name = manifest["name"].as_str().unwrap_or_default();
    let folder = out.join("staging").join(name.replace('/', "-"));
    if folder.exists() {
        fs::remove_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    for file in ["LICENSE", "NOTICE"] {
        copy_file(&repository_root().join(file), &folder.join(file))?;
    }
    Ok(folder)
}

fn npm_pack(folder: &Path, mut manifest: Value, out: &Path) -> Result<(), String> {
    // Every file of the staging folder belongs to the package.
    manifest["files"] = json!(["**/*"]);
    let text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    fs::write(folder.join("package.json"), format!("{text}\n")).map_err(|e| e.to_string())?;
    let mut pack = command(if cfg!(windows) { "npm.cmd" } else { "npm" });
    pack.current_dir(folder)
        .args(["pack", "--pack-destination"])
        .arg(out);
    run(pack)
}

fn executable(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

#[cfg(test)]
#[path = "tests/pack.rs"]
mod tests;
