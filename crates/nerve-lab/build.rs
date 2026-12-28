//! Compiles one mock into the binary: `mocks/<NERVE_LAB_MOCK>.rs` or
//! `mocks/<NERVE_LAB_MOCK>/mod.rs`, or the tracked sample. Checks run without
//! the variable, so a local mock that no longer compiles cannot break them.

use std::path::PathBuf;

fn main() {
    println!("cargo::rerun-if-env-changed=NERVE_LAB_MOCK");
    println!("cargo::rerun-if-changed=build.rs");
    // A mock can turn from a file into a folder.
    println!("cargo::rerun-if-changed=mocks");
    let name = std::env::var("NERVE_LAB_MOCK").unwrap_or_else(|_| "sample".into());
    let mocks = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("mocks");
    let single = mocks.join(format!("{name}.rs"));
    let folder = mocks.join(&name).join("mod.rs");
    let file = match (single.exists(), folder.exists()) {
        (true, false) => single,
        (false, true) => folder,
        (true, true) => {
            println!(
                "cargo::error=the mock `{name}` is both {} and {}; delete one",
                single.display(),
                folder.display()
            );
            return;
        }
        (false, false) => {
            println!(
                "cargo::error=no mock at {} or {}",
                single.display(),
                folder.display()
            );
            return;
        }
    };
    // A module, not `include!` of the mock itself: that rejects `//!` comments.
    let module = format!("#[path = {:?}]\nmod mock;\n", file.display().to_string());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("mock.rs");
    std::fs::write(out, module).expect("writing the mock module");
}
