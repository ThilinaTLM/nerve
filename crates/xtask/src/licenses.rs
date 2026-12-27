//! The licence texts each shipped package carries: of the Rust crates, through
//! `cargo-about`, and of the JavaScript bundled beside the server.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::run::{cargo, command, repository_root, run};

/// The JavaScript workspaces whose dependencies the server's bundles contain.
/// `compat-bundle` has its libraries as development dependencies.
const BUNDLED: [(&str, bool); 2] = [
    ("@nervekit/pi-sidecar", true),
    ("@nervekit/compat-bundle", false),
];

/// `local` asks no service for texts that crates left out: faster and good enough
/// to check that every licence is accepted, but not for a release.
pub fn write_licenses(
    crate_name: &str,
    javascript: bool,
    local: bool,
    folder: &Path,
) -> Result<(), String> {
    let root = repository_root();
    let mut config = root.join("about.toml");
    if local {
        let text = fs::read_to_string(&config).map_err(|e| e.to_string())?;
        config = root.join("target/about-local.toml");
        fs::write(&config, format!("no-clearly-defined = true\n{text}"))
            .map_err(|e| e.to_string())?;
    }
    let mut about = cargo(["about", "generate", "--fail", "--manifest-path"]);
    about
        .arg(root.join("crates").join(crate_name).join("Cargo.toml"))
        .arg("--config")
        .arg(config)
        .arg("--output-file")
        .arg(folder.join("THIRD_PARTY_LICENSES.txt"))
        .arg(root.join("about.hbs"));
    run(about)
        .map_err(|e| format!("{e}\nInstall it with `cargo install cargo-about --version 0.9.3 --locked --features cli`."))?;
    if javascript {
        let text = javascript_licenses()?;
        fs::write(folder.join("THIRD_PARTY_LICENSES_JS.txt"), text).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn javascript_licenses() -> Result<String, String> {
    let mut packages = std::collections::BTreeMap::new();
    for (workspace, production) in BUNDLED {
        let mut list = command("pnpm");
        list.args(["licenses", "list", "--json", "--filter", workspace]);
        if production {
            list.arg("--prod");
        }
        let output = list.output().map_err(|e| format!("cannot run pnpm: {e}"))?;
        if !output.status.success() {
            return Err(format!(
                "pnpm licenses list --filter {workspace}: {}",
                String::from_utf8_lossy(&output.stderr)
            ));
        }
        let listed: Value = serde_json::from_slice(&output.stdout)
            .map_err(|e| format!("pnpm licenses list --filter {workspace}: {e}"))?;
        for entry in listed
            .as_object()
            .into_iter()
            .flat_map(|by_license| by_license.values())
            .filter_map(Value::as_array)
            .flatten()
        {
            let name = entry["name"].as_str().unwrap_or_default();
            let license = entry["license"].as_str().unwrap_or("unknown");
            let paths = entry["paths"].as_array().into_iter().flatten();
            for path in paths.filter_map(Value::as_str) {
                packages
                    .entry(format!("{name} ({license})"))
                    .or_insert_with(|| license_files(Path::new(path)));
            }
        }
    }
    if packages.is_empty() {
        return Err("pnpm listed no packages; run `pnpm install`".to_owned());
    }
    let mut text = "Third-party JavaScript bundled into this package.\n".to_owned();
    for (package, files) in packages {
        let _ = write!(text, "\n=== {package}\n\n{files}");
    }
    Ok(text)
}

fn license_files(package: &Path) -> String {
    let mut names: Vec<_> = fs::read_dir(package)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            ["license", "licence", "copying", "notice"]
                .iter()
                .any(|start| name.starts_with(start))
        })
        .collect();
    names.sort();
    names
        .iter()
        .filter_map(|path| fs::read_to_string(path).ok())
        .collect::<Vec<_>>()
        .join("\n")
}
