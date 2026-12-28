//! Parity with the TypeScript `python_exec` (expected values in `tests/golden/python.json`). The tracebacks
//! and counts of Python itself differ between versions, so these run the same `python3`.

use nerve_compat::path::RealPath as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[cfg(target_os = "linux")]
use nerve_compat::json::canonical_by_locale;
use serde_json::{Value, json};

use super::*;

fn context(root: &Path, artifact_dir: PathBuf) -> PythonContext {
    PythonContext {
        cwd: root.to_path_buf(),
        runtime: PythonRuntime {
            command: "python3".into(),
            args: Vec::new(),
            display_path: "/usr/bin/python3".into(),
            version: "3.0.0".into(),
            source: "path",
        },
        allow_network: true,
        allow_file_write: true,
        artifact_dir: Some(artifact_dir),
        cancel: CancellationToken::new(),
        output: None,
    }
}

/// Replaces the run's values as the generator does.
#[cfg(target_os = "linux")]
fn normalize(value: &Value, files: &str, root: &str) -> Value {
    let text = value
        .to_string()
        .replace(files, "$DIR/files")
        .replace(root, "$DIR");
    // The runner's temporary folder, whatever its random name.
    let mut out = String::new();
    let mut rest = text.as_str();
    while let Some(at) = rest.find("nerve-python-") {
        let start = rest[..at]
            .rfind(['"', '\\', ' '])
            .map_or(0, |found| found + 1);
        let start = start + rest[start..at].find('/').unwrap_or(0);
        let end = at + rest[at..].find('/').unwrap_or(rest.len() - at);
        out.push_str(&rest[..start]);
        out.push_str("$WORK/");
        rest = &rest[(end + 1).min(rest.len())..];
    }
    out.push_str(rest);
    // Line numbers in Python's own frames move between its versions. The quote before
    // `, line` has one escape per level of JSON around it.
    let mut parts = out.split("<frozen runpy>");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        out.push_str("<frozen runpy>");
        match part.split_once(", line ") {
            Some((quote, rest)) if quote.trim_start_matches('\\') == "\"" => {
                out.push_str(quote);
                out.push_str(", line N");
                out.push_str(rest.trim_start_matches(|c: char| c.is_ascii_digit()));
            }
            _ => out.push_str(part),
        }
    }
    serde_json::from_str(&out).unwrap()
}

fn root(name: &str) -> PathBuf {
    // As long as the generator's folder: the budgets count the bytes of paths.
    let id = std::process::id() % 1_000_000;
    let root = std::env::temp_dir().join(format!("nerve-python-{name}-{id:06}"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    root.realpath().unwrap()
}

// Linux only: byte counts and cut points include the length of the temporary
// paths, and the expected values were recorded under Linux's `/tmp`.
#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread")]
async fn python_exec_matches_typescript() {
    let golden: Value =
        serde_json::from_str(include_str!("../../../../tests/golden/python.json")).unwrap();
    let root = root("golden");
    std::fs::write(root.join("sibling.py"), "VALUE = 'from sibling'\n").unwrap();
    std::fs::write(
        root.join("script.py"),
        "import sibling\nprint(sibling.VALUE)\n",
    )
    .unwrap();
    for (index, case) in golden.as_array().unwrap().iter().enumerate() {
        let files = root.join(format!("files-{index}"));
        let mut context = context(&root, files.clone());
        context.allow_network = case["allowNetwork"] != false;
        context.allow_file_write = case["allowFileWrite"] != false;
        let actual = match python_exec(&context, &case["args"]).await {
            Ok(result) => {
                let mut result = serde_json::to_value(result).unwrap();
                result["details"]
                    .as_object_mut()
                    .unwrap()
                    .shift_remove("durationMs");
                json!({ "result": result })
            }
            Err(error) => json!({ "error": error.to_string() }),
        };
        let actual = normalize(&actual, &files.to_string_lossy(), &root.to_string_lossy());
        let key = if case.get("result").is_some() {
            "result"
        } else {
            "error"
        };
        assert_eq!(
            canonical_by_locale(&actual[key]),
            canonical_by_locale(&normalize(&case[key], "$DIR/files", "$DIR")),
            "case {index}: {}",
            case["args"]
        );
    }
    std::fs::remove_dir_all(&root).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn time_limit_and_stop_end_a_process_that_ignores_sigterm() {
    let root = root("halted");
    let stubborn = "import signal, time\nsignal.signal(signal.SIGTERM, signal.SIG_IGN)\nprint('up', flush=True)\ntime.sleep(60)";
    let timed = context(&root, root.join("timed"));
    let result = python_exec(&timed, &json!({ "code": stubborn, "timeout": 1 }))
        .await
        .unwrap();
    let result = serde_json::to_value(result).unwrap();
    assert_eq!(result["exitCode"], 124);
    assert_eq!(result["details"]["timeoutKilled"], true);

    let mut stopped = context(&root, root.join("stopped"));
    let cancel = stopped.cancel.clone();
    let seen = Arc::new(Mutex::new(String::new()));
    let sink = seen.clone();
    // Stop once the script has ignored the signal and says so.
    stopped.output = Some(Arc::new(move |_, text| {
        let mut seen = sink.lock().unwrap();
        seen.push_str(&text);
        // Unbuffered Python writes the line and its end separately.
        if seen.ends_with('\n') {
            cancel.cancel();
        }
    }));
    let error = python_exec(&stopped, &json!({ "code": stubborn }))
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "Python execution aborted.");
    assert_eq!(*seen.lock().unwrap(), "up\n");
    std::fs::remove_dir_all(&root).unwrap();
}
