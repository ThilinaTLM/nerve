//! Embeds the browser build named by `NERVE_WEB_DIST`, which
//! `cargo xtask web-build` writes. Without it the program still builds, for
//! checks and for `--dist`.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo::rerun-if-env-changed=NERVE_WEB_DIST");
    println!("cargo::rerun-if-changed=build.rs");
    let mut files = Vec::new();
    if let Some(dist) = std::env::var_os("NERVE_WEB_DIST") {
        let dist = PathBuf::from(dist);
        println!("cargo::rerun-if-changed={}", dist.display());
        collect(&dist, &dist, &mut files);
        assert!(
            files.iter().any(|(name, _)| name == "index.html"),
            "NERVE_WEB_DIST has no index.html: {}",
            dist.display()
        );
    }
    let mut source = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    for (name, path) in &files {
        writeln!(source, "    ({name:?}, include_bytes!({path:?})),").unwrap();
    }
    source.push_str("];\n");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(out.join("files.rs"), source).unwrap();
}

/// Every file below `dir`, as its path from `root` with `/` separators.
fn collect(root: &Path, dir: &Path, files: &mut Vec<(String, PathBuf)>) {
    let entries = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("reading NERVE_WEB_DIST {}: {e}", dir.display()));
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect(root, &path, files);
        } else {
            let parts: Vec<_> = path
                .strip_prefix(root)
                .unwrap()
                .iter()
                .map(|part| part.to_str().expect("file names are UTF-8"))
                .collect();
            files.push((parts.join("/"), path.canonicalize().unwrap()));
        }
    }
    files.sort();
}
