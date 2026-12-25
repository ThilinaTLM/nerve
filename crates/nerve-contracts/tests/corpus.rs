//! The zod corpus, recorded from the reference (`release/0.44`).
//!
//! `corpus/<domain>/<Type>.jsonl` holds a header line, then one sample per
//! line: `{"in", "ok", "out"?, "issues"?}`, with zod's verdict. `out` is
//! omitted when it equals `in`. `corpus/types.rs` lists the types.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Number, Value};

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

/// The integers of a sample, as JSON pointers.
fn integers(value: &Value, pointer: String, found: &mut Vec<String>) {
    match value {
        Value::Number(number) if !number.is_f64() => found.push(pointer),
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                integers(item, format!("{pointer}/{index}"), found);
            }
        }
        Value::Object(map) => {
            for (key, item) in map {
                let key = key.replace('~', "~0").replace('/', "~1");
                integers(item, format!("{pointer}/{key}"), found);
            }
        }
        _ => {}
    }
}

fn has_whole_float(value: &Value) -> bool {
    match value {
        Value::Number(number) => {
            number.is_f64()
                && number
                    .as_f64()
                    .is_some_and(|n| n.fract() == 0.0 && n.abs() <= 9e15)
        }
        Value::Array(items) => items.iter().any(has_whole_float),
        Value::Object(map) => map.values().any(has_whole_float),
        _ => false,
    }
}

/// Feeds each number of a sample as `1.0` and checks that it is written as `1`.
/// Integer types refuse that form, so those positions stay as they are.
fn whole_numbers<T: DeserializeOwned + Serialize>(out: &Value) -> Result<(), String> {
    let mut pointers = Vec::new();
    integers(out, String::new(), &mut pointers);
    let mut floated = out.clone();
    for pointer in pointers {
        let mut tried = floated.clone();
        let slot = tried
            .pointer_mut(&pointer)
            .expect("a pointer of this value");
        *slot = Value::Number(Number::from_f64(slot.as_f64().unwrap()).unwrap());
        if serde_json::from_value::<T>(tried.clone()).is_ok() {
            floated = tried;
        }
    }
    let Ok(typed) = serde_json::from_value::<T>(floated) else {
        return Ok(()); // The round trip test reports this.
    };
    let text = serde_json::to_string(&typed).map_err(|error| error.to_string())?;
    let written: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    if has_whole_float(&written) {
        Err(format!("writes a whole number with a fraction: {text}"))
    } else {
        Ok(())
    }
}

type Check = fn(&Value) -> Result<(), String>;
type Parse = fn(&Value) -> Result<Value, nerve_contracts::Issues>;

type Entry = (
    &'static str,
    Check,
    Check,
    Parse,
    nerve_contracts::shape::ShapeRef,
);

macro_rules! corpus_types {
    ($($name:ident),* $(,)?) => {
        const TYPES: &[Entry] = &[$((
            stringify!($name),
            round_trip::<nerve_contracts::$name>,
            whole_numbers::<nerve_contracts::$name>,
            nerve_contracts::normalize::<nerve_contracts::$name>,
            <nerve_contracts::$name as nerve_contracts::Contract>::shape,
        )),*];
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

/// Runs a check over every accepted sample of every corpus file.
fn each_accepted(pick: fn(&Entry) -> Check) {
    let mut paths = Vec::new();
    files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus"),
        &mut paths,
    );
    assert_eq!(paths.len(), TYPES.len(), "files and corpus/types.rs differ");
    let mut failures = Vec::new();
    for path in paths {
        let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
        let Some(entry) = TYPES.iter().find(|entry| entry.0 == name) else {
            failures.push(format!("{name}: not listed in corpus/types.rs"));
            continue;
        };
        let check = pick(entry);
        let text = fs::read_to_string(&path).unwrap();
        for line in text.lines().skip(1).filter(|line| !line.is_empty()) {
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

#[test]
fn serde_round_trips_every_accepted_sample() {
    each_accepted(|entry| entry.1);
}

#[test]
fn whole_numbers_are_written_without_a_fraction() {
    each_accepted(|entry| entry.2);
}

/// Same verdict, same normalized bytes and same issues as zod. Schemas with a
/// check written by hand that does not run yet are left out.
#[test]
fn reads_as_zod_does() {
    let mut paths = Vec::new();
    files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus"),
        &mut paths,
    );
    paths.sort();
    let mut failures = Vec::new();
    for path in paths {
        let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
        let Some(&(.., parse, shape)) = TYPES.iter().find(|entry| entry.0 == name) else {
            continue;
        };
        if shape().has_custom() {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for line in text.lines().skip(1).filter(|line| !line.is_empty()) {
            let case: Value = serde_json::from_str(line).unwrap();
            let expected = if case["ok"] == Value::Bool(true) {
                format!("ok {}", case.get("out").unwrap_or(&case["in"]))
            } else {
                format!("no {}", case["issues"])
            };
            let read = match parse(&case["in"]) {
                Ok(out) => format!("ok {out}"),
                Err(issues) => format!("no {}", serde_json::to_string(&issues).unwrap()),
            };
            if read != expected {
                failures.push(format!(
                    "{name}: {}\n    zod  {expected}\n    rust {read}",
                    case["in"]
                ));
                break;
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} types differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
