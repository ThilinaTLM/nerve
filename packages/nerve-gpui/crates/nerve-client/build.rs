//! Tells the client which Nerve version it is: the root `package.json`, which a
//! release writes and the daemon reports as its own version.

fn main() {
    let manifest = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../../package.json");
    println!("cargo::rerun-if-changed={manifest}");
    println!("cargo::rerun-if-changed=build.rs");
    let text = std::fs::read_to_string(manifest).expect("reading the root package.json");
    let package: serde_json::Value = serde_json::from_str(&text).expect("parsing package.json");
    let version = package["version"].as_str().expect("package.json version");
    println!("cargo::rustc-env=NERVE_VERSION={version}");
}
