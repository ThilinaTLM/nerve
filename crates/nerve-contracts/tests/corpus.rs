//! The zod corpus, recorded from the reference (`release/0.44`).
//!
//! `corpus/<domain>/<Type>.jsonl` holds a header line, then one sample per
//! line: `{"in", "ok", "out"?, "issues"?}`, with zod's verdict. `out` is
//! omitted when it equals `in`. `corpus/types.rs` lists the types.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// Plain serde reads what zod accepted and writes back the same values. Key
/// order may differ: serde writes the tag of a tagged or flattened union first.
fn round_trip<T: DeserializeOwned + Serialize>(out: &Value) -> Result<(), String> {
    let typed: T = serde_json::from_value(out.clone()).map_err(|error| error.to_string())?;
    let written = serde_json::to_value(&typed).map_err(|error| error.to_string())?;
    if written == *out {
        Ok(())
    } else {
        Err(format!("wrote {written}\n    for {out}"))
    }
}

type RoundTrip = fn(&Value) -> Result<(), String>;

macro_rules! corpus_types {
    ($($name:ident),* $(,)?) => {
        const TYPES: &[(&str, RoundTrip)] =
            &[$((stringify!($name), round_trip::<nerve_contracts::$name>)),*];
    };
}

include!("corpus/types.rs");

fn files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "jsonl") {
            found.push(path);
        }
    }
}

#[test]
fn serde_round_trips_every_accepted_sample() {
    let mut paths = Vec::new();
    files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus"),
        &mut paths,
    );
    assert_eq!(paths.len(), TYPES.len(), "files and corpus/types.rs differ");
    let mut failures = Vec::new();
    for path in paths {
        let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
        let Some((_, check)) = TYPES.iter().find(|(known, _)| *known == name) else {
            failures.push(format!("{name}: not listed in corpus/types.rs"));
            continue;
        };
        for line in fs::read_to_string(&path)
            .unwrap()
            .lines()
            .skip(1)
            .filter(|line| !line.is_empty())
        {
            let case: Value = serde_json::from_str(line).unwrap();
            if case["ok"] != Value::Bool(true) {
                continue;
            }
            let out = case.get("out").unwrap_or(&case["in"]);
            if let Err(error) = check(out) {
                failures.push(format!("{name}: {error}"));
                break;
            }
        }
    }
    failures.sort();
    assert!(
        failures.is_empty(),
        "{} types differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
