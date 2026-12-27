//! The browser client: `xtask web-build` builds the folder `nerve-web-serve`
//! serves or embeds, and `xtask web` serves it for a dev slot.
//!
//! `web-build [--release] [--serve]` writes `target/web/<profile>/dist`
//! (`--serve` also builds `nerve-web-serve` around it); `web-build --npm
//! [--quick] [--out DIR]` builds the two static Linux programs of
//! `@nervekit/web`; `--quick`, for checking the packaging, does not
//! optimise the page and compresses it little.
//! `web [--slot N] [--release] [web args]` hands other arguments to
//! `nerve-server web`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

use crate::dev;
use crate::js::copy_file;
use crate::run::{cargo, command, repository_root, run};
use crate::slot::Slot;

const TARGET: &str = "wasm32-unknown-unknown";
/// Static, so that they run whatever the distribution's C library is.
const NPM_TARGETS: [(&str, &str); 2] = [
    ("linux-x64", "x86_64-unknown-linux-musl"),
    ("linux-arm64", "aarch64-unknown-linux-musl"),
];
const PAGE_FONTS: [&str; 2] = ["Outfit-Regular.ttf", "Outfit-Medium.ttf"];
const INSTALL_FILES: [&str; 4] = [
    "apple-touch-icon.png",
    "pwa-192x192.png",
    "pwa-512x512.png",
    "pwa-maskable-512x512.png",
];
const USAGE: &str = "usage: xtask web-build [--release] [--serve|--npm [--quick] [--out DIR]]";
/// Brotli qualities. The best takes minutes for the module.
const BEST_COMPRESSION: u8 = 11;
const QUICK_COMPRESSION: u8 = 1;
/// `brotli` is not a dependency; Node has it.
const COMPRESS: &str = r#"
const { readFileSync, writeFileSync, rmSync } = require("node:fs");
const { brotliCompressSync, constants: c } = require("node:zlib");
const [quality, ...paths] = process.argv.slice(1);
for (const path of paths) {
  const bytes = readFileSync(path);
  writeFileSync(`${path}.br`, brotliCompressSync(bytes, { params: {
    [c.BROTLI_PARAM_QUALITY]: Number(quality),
    [c.BROTLI_PARAM_LGWIN]: c.BROTLI_MAX_WINDOW_BITS,
    [c.BROTLI_PARAM_SIZE_HINT]: bytes.length,
  } }));
  rmSync(path);
}
"#;

pub fn run_web_build(args: &[String]) -> Result<(), String> {
    let mut release = false;
    let mut serve = false;
    let mut npm = false;
    let mut quick = false;
    let mut out = repository_root().join("target/web-bins");
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--release" => release = true,
            "--serve" => serve = true,
            "--npm" => npm = true,
            "--quick" => quick = true,
            "--out" => {
                out = args
                    .next()
                    .map(PathBuf::from)
                    .ok_or("--out takes a folder")?;
            }
            _ => {
                return Err(USAGE.into());
            }
        }
    }
    if quick && (release || !npm) {
        return Err(USAGE.into());
    }
    let compression = match (npm, quick) {
        (true, true) => Some(QUICK_COMPRESSION),
        (true, false) => Some(BEST_COMPRESSION),
        (false, _) => release.then_some(BEST_COMPRESSION),
    };
    let profile = match (npm, quick) {
        (true, true) => "dev",
        (true, false) => "release",
        (false, _) => page_profile(release),
    };
    let dist = build(profile, compression)?;
    println!("browser client: {}", dist.display());
    if npm {
        return build_static(&dist, &out);
    }
    if serve {
        run(serve_build(&dist, release))?;
    }
    Ok(())
}

pub fn run_web(args: &[String]) -> Result<(), String> {
    let mut args = args.to_vec();
    let slot = Slot::from_args(&repository_root(), &mut args)?;
    let release = args.iter().any(|arg| arg == "--release");
    args.retain(|arg| arg != "--release");
    let profile = if release {
        dev::Profile::Release
    } else {
        dev::Profile::Debug
    };
    dev::build_server(profile)?;
    let mut server = Command::new(dev::binary(profile, "nerve-server"));
    server.current_dir(repository_root()).arg("web");
    slot.apply(&mut server);
    server.env("NERVE_ASSETS_DIR", crate::js::assets_dir());
    // Pairing only talks to the running server, so nothing else is built.
    if args.iter().all(|arg| arg != "pair") {
        let dist = build(page_profile(release), release.then_some(BEST_COMPRESSION))?;
        run(serve_build(&dist, release))?;
        server
            .arg("--web-serve")
            .arg(dev::binary(profile, "nerve-web-serve"))
            .args(["--port", &(5272 + slot.number).to_string()])
            .arg("--dist")
            .arg(&dist);
    }
    server.args(&args);
    run(server)
}

fn page_profile(release: bool) -> &'static str {
    if release { "release" } else { "web-dev" }
}

fn serve_build(dist: &Path, release: bool) -> Command {
    let mut build = cargo(["build", "-p", "nerve-web-serve"]);
    if release {
        build.arg("--release");
    }
    build.env("NERVE_WEB_DIST", dist);
    build
}

fn build_static(dist: &Path, out: &Path) -> Result<(), String> {
    for (platform, target) in NPM_TARGETS {
        add_target(target)?;
        let mut build = serve_build(dist, true);
        // Rust brings its own linker and C library for these.
        let linker = format!(
            "CARGO_TARGET_{}_LINKER",
            target.to_uppercase().replace('-', "_")
        );
        build
            .args(["--locked", "--target", target])
            .env(linker, "rust-lld");
        run(build)?;
        copy_file(
            &target_dir().join(target).join("release/nerve-web-serve"),
            &out.join(format!("nerve-web-serve.{platform}")),
        )?;
    }
    Ok(())
}

fn add_target(target: &str) -> Result<(), String> {
    let mut add = command("rustup");
    add.args(["target", "add", target]);
    run(add)
}

fn target_dir() -> PathBuf {
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| repository_root().join("target"), PathBuf::from);
    repository_root().join(target)
}

/// The build's folder: `index.html` and what installing the page needs, and
/// everything else in a folder named after its contents, so that browsers can
/// keep those files.
fn build(profile: &str, compression: Option<u8>) -> Result<PathBuf, String> {
    let root = repository_root();
    add_target(TARGET)?;
    run(cargo([
        "build",
        "-p",
        "nerve-web",
        "--target",
        TARGET,
        "--profile",
        profile,
    ]))?;
    let out = root.join("target/web").join(profile);
    let generated = out.join("generated");
    let dist = out.join("dist");
    if out.exists() {
        fs::remove_dir_all(&out).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(&generated).map_err(|e| e.to_string())?;

    let mut bindgen = Command::new(wasm_bindgen()?);
    bindgen.args(["--target", "web", "--no-typescript", "--out-dir"]);
    bindgen.arg(&generated);
    // Function names are a fifth of the module; `web-dev` keeps them for
    // readable stack traces.
    if profile == "release" {
        bindgen.arg("--remove-name-section");
    }
    bindgen.arg(
        target_dir()
            .join(TARGET)
            .join(if profile == "dev" { "debug" } else { profile })
            .join("nerve_web.wasm"),
    );
    run(bindgen)?;

    let page = root.join("crates/nerve-web");
    let mut files = vec![
        ("boot.js".to_owned(), page.join("boot.js")),
        ("push.js".to_owned(), page.join("push.js")),
    ];
    for font in PAGE_FONTS {
        files.push((font.to_owned(), root.join("assets/fonts").join(font)));
    }
    let mut names: Vec<String> = fs::read_dir(&generated)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort();
    for name in names {
        let path = generated.join(&name);
        files.push((name, path));
    }

    let mut hash = Sha256::new();
    let mut wasm_bytes = None;
    for (name, path) in &files {
        let bytes = read(path)?;
        hash.update(name);
        hash.update(&bytes);
        if name == "nerve_web_bg.wasm" {
            wasm_bytes = Some(bytes.len());
        }
    }
    let wasm_bytes = wasm_bytes.ok_or("wasm-bindgen wrote no nerve_web_bg.wasm")?;
    let version: String = hash
        .finalize()
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let folder = dist.join(&version);
    let mut copied = Vec::new();
    for (name, path) in &files {
        let to = folder.join(name);
        copy_file(path, &to)?;
        copied.push(to);
    }
    if let Some(quality) = compression {
        let mut compress = command("node");
        compress
            .args(["-e", COMPRESS, &quality.to_string()])
            .args(&copied);
        run(compress)?;
    }

    let mut html = String::from_utf8(read(&page.join("index.html"))?).map_err(|e| e.to_string())?;
    for name in ["boot.js"].iter().chain(&PAGE_FONTS) {
        html = fill_in(
            &html,
            &format!("\"./{name}\""),
            &format!("\"./{version}/{name}\""),
        )?;
    }
    // Browsers count a download unpacked, whatever its `Content-Length` says.
    html = fill_in(
        &html,
        "data-bytes=\"0\"",
        &format!("data-bytes=\"{wasm_bytes}\""),
    )?;
    fs::write(dist.join("index.html"), html).map_err(|e| e.to_string())?;
    // At the root, under one name: a browser looks for it there again.
    copy_file(&page.join("sw.js"), &dist.join("sw.js"))?;
    let manifest = "manifest.webmanifest";
    copy_file(&page.join(manifest), &dist.join(manifest))?;
    for name in INSTALL_FILES {
        copy_file(&root.join("assets/web-icons").join(name), &dist.join(name))?;
    }
    Ok(dist)
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Every `text` in the page replaced; the page must have it.
fn fill_in(html: &str, text: &str, value: &str) -> Result<String, String> {
    if !html.contains(text) {
        return Err(format!("index.html has no {text}"));
    }
    Ok(html.replace(text, value))
}

/// The tool, at the version of the library in `Cargo.lock`; installed into
/// `target/web-tools`, or the folder `NERVE_WEB_TOOLS` names, on the first run.
fn wasm_bindgen() -> Result<PathBuf, String> {
    let root = repository_root();
    let lock = String::from_utf8(read(&root.join("Cargo.lock"))?).map_err(|e| e.to_string())?;
    let version = lock
        .split_once("name = \"wasm-bindgen\"\nversion = \"")
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(version, _)| version.to_owned())
        .ok_or("Cargo.lock has no wasm-bindgen")?;
    let tools = std::env::var_os("NERVE_WEB_TOOLS")
        .map_or_else(|| root.join("target/web-tools"), PathBuf::from);
    let tool = tools
        .join("bin")
        .join(format!("wasm-bindgen{}", std::env::consts::EXE_SUFFIX));
    let installed = Command::new(&tool)
        .arg("--version")
        .output()
        .ok()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned());
    if installed
        .as_deref()
        .and_then(|v| v.split_whitespace().nth(1))
        != Some(version.as_str())
    {
        let mut install = cargo([
            "install",
            "wasm-bindgen-cli",
            "--version",
            &version,
            "--locked",
            "--root",
        ]);
        install.arg(&tools);
        run(install)?;
    }
    Ok(tool)
}
