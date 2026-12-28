//! `xtask lab [mock] [lab args]`: shows a UI mock from
//! `crates/nerve-lab/mocks` in a window, without a daemon. Saving the mock, the
//! lab, `nerve-ui` or `nerve-app` rebuilds it and reopens it on the same selection.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, SystemTime};

use crate::run::{cargo, repository_root, run};

const WATCHED: [&str; 4] = [
    "crates/nerve-lab/mocks",
    "crates/nerve-lab/src",
    "crates/nerve-ui/src",
    "crates/nerve-app/src",
];

pub fn run_lab(args: &[String]) -> Result<(), String> {
    let mut args: Vec<String> = args.iter().filter(|a| *a != "--").cloned().collect();
    let mock = if args.first().is_some_and(|arg| !arg.starts_with('-')) {
        args.remove(0)
    } else {
        "sample".to_owned()
    };
    let root = repository_root();
    let mocks = root.join("crates/nerve-lab/mocks");
    let names = mock_names(&mocks).map_err(|e| e.to_string())?;
    if !names.contains(&mock) {
        return Err(format!("no mock `{mock}`; there are: {}", names.join(", ")));
    }
    let selections = root.join("target/lab");
    fs::create_dir_all(&selections).map_err(|e| e.to_string())?;
    let selection = selections.join(format!("{mock}.json"));
    let target =
        std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| "target".into(), PathBuf::from);
    let binary = root
        .join(target)
        .join("debug")
        .join(format!("nerve-lab{}", std::env::consts::EXE_SUFFIX));
    let build = || {
        let mut build = cargo(["build", "-p", "nerve-lab"]);
        build.env("NERVE_LAB_MOCK", &mock);
        run(build)
    };

    let mut seen = newest(&root);
    build()?;
    let open = |extra: &[String]| -> Result<Child, String> {
        Command::new(&binary)
            .arg("--selection")
            .arg(&selection)
            .args(extra)
            .spawn()
            .map_err(|e| format!("the lab: {e}"))
    };
    // Later windows restore the selection file instead of the arguments.
    let mut window = Some(open(&args)?);
    loop {
        std::thread::sleep(Duration::from_millis(200));
        if let Some(child) = &mut window
            && let Some(status) = child.try_wait().map_err(|e| e.to_string())?
        {
            if status.success() {
                return Ok(());
            }
            println!("the lab stopped; save a change to reopen it");
            window = None;
        }
        let changed = newest(&root);
        if changed > seen {
            // Editors write a file in several steps.
            std::thread::sleep(Duration::from_millis(150));
            seen = newest(&root);
            if build().is_err() {
                println!("the build failed; save a change to try again");
                continue;
            }
            if let Some(mut child) = window.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
            window = Some(open(&[])?);
        }
    }
}

/// The mocks there are: `<name>.rs`, or a folder with a `mod.rs`.
fn mock_names(mocks: &Path) -> std::io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(mocks)? {
        let path = entry?.path();
        let mock = if path.is_dir() {
            path.join("mod.rs").is_file()
        } else {
            path.extension().is_some_and(|end| end == "rs")
        };
        if mock && let Some(name) = path.file_stem() {
            names.push(name.to_string_lossy().into_owned());
        }
    }
    names.sort();
    Ok(names)
}

/// The latest change of a watched file.
fn newest(root: &Path) -> SystemTime {
    fn below(path: &Path) -> SystemTime {
        let own = fs::metadata(path)
            .and_then(|meta| meta.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        fs::read_dir(path)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|entry| below(&entry.path()))
            .fold(own, SystemTime::max)
    }
    WATCHED
        .iter()
        .map(|folder| below(&root.join(folder)))
        .max()
        .unwrap_or(SystemTime::UNIX_EPOCH)
}
