//! Generates the contract types from `packages/contracts` at build time:
//! exports the JSON Schema with Node (`scripts/export-native-client-schema.ts`,
//! through the repository's pnpm install), then turns it into Rust with
//! `nerve-codegen`. Needs Node and `pnpm install` at the repository root.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let contracts = manifest.join("../../packages/contracts");
    let contracts = contracts
        .canonicalize()
        .unwrap_or_else(|_| panic!("packages/contracts not found at {}", contracts.display()));
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let schema_path = out.join("contracts.schema.json");

    for path in [
        "src",
        "scripts/export-native-client-schema.ts",
        "package.json",
    ] {
        println!("cargo::rerun-if-changed={}", contracts.join(path).display());
    }
    println!("cargo::rerun-if-changed=build.rs");

    export_schema(&contracts, &schema_path);
    let schema = std::fs::read_to_string(&schema_path).expect("reading the exported schema");
    let source = nerve_codegen::generate(&schema)
        .unwrap_or_else(|e| panic!("generating contract types: {e:#}"));
    std::fs::write(out.join("generated.rs"), source).expect("writing generated.rs");
}

/// Runs the export script with the repository's `tsx`.
fn export_schema(contracts: &Path, schema_path: &Path) {
    // tsx is a root devDependency, hoisted to the root node_modules. Run its
    // CLI script with Node: `.bin/tsx` is a shell script, which Windows
    // cannot execute directly.
    let tsx = contracts.join("../../node_modules/tsx/dist/cli.mjs");
    if !tsx.exists() {
        panic!(
            "{} is missing: install Node and run `pnpm install` at the repository root \
             (nerve-contracts generates its types from packages/contracts)",
            tsx.display()
        );
    }
    let status = Command::new("node")
        .arg(&tsx)
        .arg("scripts/export-native-client-schema.ts")
        .arg(schema_path)
        .current_dir(contracts)
        .status()
        .unwrap_or_else(|e| panic!("running {}: {e} (is Node installed?)", tsx.display()));
    if !status.success() {
        panic!("exporting the contracts schema failed ({status})");
    }
}
