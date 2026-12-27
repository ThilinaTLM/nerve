use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::*;
use crate::compat_js::CompatBundle;

struct Fixture(PathBuf);

impl Fixture {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("nerve-files-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(nerve_compat::path::realpath(path).unwrap())
    }

    #[cfg(unix)]
    fn reset(&self, files: &Value) {
        std::fs::remove_dir_all(&self.0).unwrap();
        for (name, content) in files.as_object().unwrap() {
            let path = self.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let content = content.as_str().unwrap();
            // The image is bytes written as Latin-1.
            let bytes = if name == "img.png" {
                content.chars().map(|c| c as u8).collect()
            } else {
                content.as_bytes().to_vec()
            };
            std::fs::write(path, bytes).unwrap();
        }
    }

    fn context(&self) -> FileContext {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        FileContext {
            cwd: self.0.clone(),
            files: FileQueue::default(),
            libraries: PolicyHost::start(CompatBundle::load(&assets).unwrap()).unwrap(),
            cancel: CancellationToken::new(),
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn run(context: &FileContext, tool: &str, args: &Value) -> Result<Value, ToolError> {
    let result = match tool {
        "read" => read::read(context, args).await,
        "write" => write::write(context, args).await,
        "grep" => search::grep(context, args).await,
        "find" => search::find(context, args).await,
        "ls" => ls::ls(context, args).await,
        _ => edit::edit(context, args).await,
    }?;
    Ok(serde_json::to_value(result).unwrap())
}

#[cfg(unix)]
#[tokio::test]
async fn answers_as_the_typescript_file_tools() {
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/files.json");
    let golden = std::fs::read_to_string(golden).unwrap();
    let fixture = Fixture::new("golden");
    let golden: Value =
        serde_json::from_str(&golden.replace("$ROOT", fixture.0.to_str().unwrap())).unwrap();
    let context = fixture.context();
    let text = nerve_compat::json::canonical_by_locale;
    for case in golden["cases"].as_array().unwrap() {
        fixture.reset(&golden["files"]);
        let (tool, args) = (case["tool"].as_str().unwrap(), &case["args"]);
        let name = format!("{tool} {args:.200}");
        match run(&context, tool, args).await {
            Ok(result) => assert_eq!(text(&result), text(&case["result"]), "{name}"),
            Err(ToolError::Failed {
                code,
                message,
                details,
                retryable,
            }) => {
                let error = json!({
                    "code": code, "message": message,
                    "details": details, "retryable": retryable,
                });
                assert_eq!(text(&error), text(&case["error"]), "{name}");
            }
            Err(other) => panic!("{name}: {other}"),
        }
        if let Some(expected) = case["changed"].as_str() {
            let path = fixture.0.join(args["path"].as_str().unwrap());
            assert_eq!(std::fs::read_to_string(path).unwrap(), expected, "{name}");
        }
    }
}

#[tokio::test]
async fn edit_refuses_other_encodings_and_a_cancelled_call_changes_nothing() {
    let fixture = Fixture::new("refuse");
    let bytes = b"alpha\ncaf\xe9\n";
    std::fs::write(fixture.0.join("l1.txt"), bytes).unwrap();
    let context = fixture.context();
    let args = json!({ "path": "l1.txt", "edits": [{ "oldText": "alpha", "newText": "b" }] });
    let error = run(&context, "edit", &args).await.unwrap_err();
    assert_eq!(
        error.to_string(),
        "l1.txt is not valid UTF-8; editing it would corrupt it."
    );
    context.cancel.cancel();
    let args = json!({ "path": "l1.txt", "content": "x" });
    let error = run(&context, "write", &args).await.unwrap_err();
    assert!(matches!(error, ToolError::Cancelled { .. }));
    assert_eq!(std::fs::read(fixture.0.join("l1.txt")).unwrap(), bytes);
}

#[test]
fn a_tilde_path_is_under_the_home_directory() {
    let home = std::env::home_dir().unwrap();
    let base = std::path::Path::new("/project");
    assert_eq!(
        crate::exec::path::resolve_tool_path(base, "~/a"),
        home.join("a")
    );
}

#[test]
fn git_bash_paths_name_windows_paths() {
    let temp = std::path::Path::new(r"C:\Temp\");
    let native = |input| path::git_bash_path(input, temp);
    assert_eq!(native("/tmp").as_deref(), Some(r"C:\Temp"));
    assert_eq!(native("/tmp/a/b").as_deref(), Some(r"C:\Temp/a/b"));
    assert_eq!(native("/c/x").as_deref(), Some("C:/x"));
    assert_eq!(native("/tmpfile"), None);
    assert_eq!(native("/etc/hosts"), None);
}
