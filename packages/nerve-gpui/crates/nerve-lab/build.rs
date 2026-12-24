//! Compiles one mock into the binary: `mocks/<NERVE_LAB_MOCK>.rs`, or the
//! tracked sample. Checks run without the variable, so a local mock that no
//! longer compiles cannot break them.

use std::path::PathBuf;

fn main() {
    println!("cargo::rerun-if-env-changed=NERVE_LAB_MOCK");
    println!("cargo::rerun-if-changed=build.rs");
    let name = std::env::var("NERVE_LAB_MOCK").unwrap_or_else(|_| "sample".into());
    let mocks = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("mocks");
    let file = mocks.join(format!("{name}.rs"));
    if !file.exists() {
        println!("cargo::error=no mock at {}", file.display());
        return;
    }
    // A module, not `include!` of the mock itself: that rejects `//!` comments.
    let module = format!("#[path = {:?}]\nmod mock;\n", file.display().to_string());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("mock.rs");
    std::fs::write(out, module).expect("writing the mock module");
}
