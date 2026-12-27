use std::path::PathBuf;

use serde_json::{Value, json};

use nerve_contracts::PermissionDecision;
use nerve_process::shell::Platform;

use super::*;
use crate::catalog::Catalog;
use crate::compat_js::{CompatBundle, PolicyHost};

fn crate_path(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn read(path: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(crate_path(path)).unwrap()).unwrap()
}

/// `text` as it stands inside a JSON string.
fn json_text(text: &str) -> String {
    let quoted = Value::from(text).to_string();
    quoted[1..quoted.len() - 1].to_owned()
}

/// The directory tree of the corpus, removed when dropped.
struct Fixture(PathBuf);

impl Fixture {
    fn new(corpus: &Value, name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("nerve-policy-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        let path = nerve_compat::path::realpath(path).unwrap();
        let entries = |key: &str| corpus[key].as_array().unwrap().clone();
        for dir in entries("directories") {
            std::fs::create_dir_all(path.join(dir.as_str().unwrap())).unwrap();
        }
        for file in entries("files") {
            std::fs::write(path.join(file.as_str().unwrap()), "x").unwrap();
        }
        #[cfg(unix)]
        for link in entries("links") {
            let target = path.join(link[1].as_str().unwrap());
            std::os::unix::fs::symlink(target, path.join(link[0].as_str().unwrap())).unwrap();
        }
        Self(path)
    }

    /// Replaces `$ROOT` in a JSON value with this directory.
    fn expand(&self, value: &Value) -> Value {
        let text = value
            .to_string()
            .replace("$ROOT", &json_text(&self.0.to_string_lossy()));
        serde_json::from_str(&text).unwrap()
    }

    fn roots(&self, corpus: &Value) -> PermissionRoots {
        let root = |name: &str| self.0.join(corpus["roots"][name].as_str().unwrap());
        PermissionRoots {
            project: root("project"),
            nerve_home: root("nerve_home"),
            nerve_data: root("nerve_data"),
            plans: root("plans"),
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn host() -> PolicyHost {
    PolicyHost::start(CompatBundle::load(&crate_path("assets")).unwrap()).unwrap()
}

fn requests(
    catalog: &Catalog,
    host: &PolicyHost,
    corpus: &Value,
    fixture: &Fixture,
) -> Vec<Result<PermissionRequest, PolicyError>> {
    let roots = fixture.roots(corpus);
    corpus["calls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|call| {
            normalize_request(
                catalog,
                host,
                NormalizeInput {
                    tool_name: call[0].as_str().unwrap(),
                    args: fixture.expand(&call[1]),
                    roots: &roots,
                    cwd: None,
                    project_id: Some("p".to_owned()),
                    conversation_id: "c".to_owned(),
                    tool_scope: None,
                    argument_risk: None,
                },
            )
        })
        .collect()
}

fn rules(value: &Value) -> Vec<nerve_contracts::PermissionRule> {
    serde_json::from_value(value.clone()).unwrap()
}

/// Symlinks in the fixture need Unix.
#[cfg(unix)]
#[test]
fn decides_as_the_typescript_policy() {
    let corpus = read("tests/golden/policy-corpus.json");
    let golden = read("tests/golden/policy.json");
    let fixture = Fixture::new(&corpus, "decide");
    let golden = fixture.expand(&golden);
    let (catalog, host) = (Catalog::new().unwrap(), host());
    let requests = requests(&catalog, &host, &corpus, &fixture);
    for (request, expected) in requests.iter().zip(golden["errors"].as_array().unwrap()) {
        let error = request.as_ref().err().map(ToString::to_string);
        // The URL parser's wording differs.
        if expected != "Invalid URL" {
            assert_eq!(error.as_deref(), expected.as_str());
        } else {
            assert!(error.is_some());
        }
    }
    for case in golden["policies"].as_array().unwrap() {
        let selected = built_in_rule_set(case["set"].as_str().unwrap()).unwrap();
        let overlaid = case["overlaid"] == true;
        let overlay = |id: &str, key: &str| nerve_contracts::PermissionOverlay {
            rule_set_id: id.to_owned(),
            rules: rules(&corpus[key]),
        };
        let user = overlay(&selected.id, "userRules");
        let project = overlay(&selected.id, "projectRules");
        let conversation = overlay("other", "userRules");
        let mut input = ComposeInput::new(selected);
        input.subagent = case["subagent"] == true;
        if overlaid {
            input.user_overlay = Some(&user);
            input.project_overlay = Some(&project);
            input.conversation_overlay = Some(&conversation);
            input.ignored_overlays = serde_json::from_value(corpus["ignored"].clone()).unwrap();
        }
        let policy = compose(input).unwrap();
        let name = format!("{} {} {overlaid}", selected.id, case["subagent"]);
        assert_eq!(
            policy.snapshot_hash,
            case["hash"].as_str().unwrap(),
            "{name}"
        );
        let known: Vec<_> = requests.iter().filter_map(|r| r.as_ref().ok()).collect();
        let prepared = prepare(&host, &policy, &known).unwrap();
        for (index, expected) in case["results"].as_array().unwrap().iter().enumerate() {
            let Ok(request) = &requests[index] else {
                continue;
            };
            let result = evaluate(&policy, request, &prepared).unwrap().unwrap();
            let actual = serde_json::to_value(result).unwrap();
            // Contract numbers are `f64`; JavaScript writes `1.0` as `1`.
            let text = nerve_compat::json::canonical_by_locale;
            assert_eq!(
                text(&actual),
                text(expected),
                "{name} {}",
                corpus["calls"][index]
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn admits_scripts_as_the_typescript_policy() {
    let golden = read("tests/golden/policy.json");
    let (catalog, host) = (Catalog::new().unwrap(), host());
    // `quick_script` is registered by its owner; these are its permission fields.
    let mut script_tool = (*catalog.require("web_fetch", None).unwrap()).clone();
    script_tool.permission_metadata.groups = vec!["quickScript".to_owned()];
    script_tool.permission_metadata.kind = nerve_contracts::ToolKind::Integration;
    for case in golden["scripts"].as_array().unwrap() {
        let selected = built_in_rule_set(case["set"].as_str().unwrap()).unwrap();
        let user = nerve_contracts::PermissionOverlay {
            rule_set_id: selected.id.clone(),
            rules: rules(&case["rules"]),
        };
        let mut input = ComposeInput::new(selected);
        input.user_overlay = Some(&user);
        let policy = compose(input).unwrap();
        let calls: Vec<_> = case["calls"]
            .as_array()
            .unwrap()
            .iter()
            .map(|call| {
                let risk = match call["risk"].as_str().unwrap() {
                    "none" => OperationRisk::None,
                    "read" => OperationRisk::Read,
                    "external_read" => OperationRisk::ExternalRead,
                    "write" => OperationRisk::Write,
                    "external_write" => OperationRisk::ExternalWrite,
                    _ => OperationRisk::Destructive,
                };
                let operation = call["operation"].as_str().unwrap().to_owned();
                let extension_id = operation
                    .starts_with("jira.")
                    .then(|| "atlassian".to_owned());
                let call = ScriptCall {
                    operation,
                    risk,
                    targets: serde_json::from_value(call["targets"].clone()).unwrap(),
                    extension_id,
                };
                let request = operation_request(&script_tool.permission_metadata, &call, "c", None);
                (call, request)
            })
            .collect();
        let known: Vec<_> = calls.iter().map(|(_, request)| request).collect();
        let prepared = prepare(&host, &policy, &known).unwrap();
        let script = serde_json::from_value(case["script"].clone()).unwrap();
        let admission = compose_script_admission(&policy, script, &calls, &prepared)
            .unwrap()
            .unwrap();
        let actual = json!({
            "result": serde_json::to_value(admission.result).unwrap(),
            "byOperations": admission.by_operations,
        });
        assert_eq!(
            actual, case["admission"],
            "{} {}",
            case["set"], case["calls"]
        );
    }
}

#[test]
fn a_changed_policy_or_request_needs_new_preparation() {
    let corpus = read("tests/golden/policy-corpus.json");
    let fixture = Fixture::new(&corpus, "stale");
    let (catalog, host) = (Catalog::new().unwrap(), host());
    let requests = requests(&catalog, &host, &corpus, &fixture);
    let bash = requests
        .iter()
        .filter_map(|r| r.as_ref().ok())
        .find(|r| r.tool_name == "bash")
        .unwrap();
    let selected = built_in_rule_set("supervised").unwrap();
    let overlay = nerve_contracts::PermissionOverlay {
        rule_set_id: selected.id.clone(),
        rules: rules(&corpus["userRules"]),
    };
    let mut input = ComposeInput::new(selected);
    input.user_overlay = Some(&overlay);
    let policy = compose(input).unwrap();
    let plain = compose(ComposeInput::new(selected)).unwrap();
    let other = prepare(&host, &plain, &[bash]).unwrap();
    assert_eq!(evaluate(&policy, bash, &other).unwrap(), Err(Stale));
    let empty = prepare(&host, &policy, &[]).unwrap();
    assert_eq!(evaluate(&policy, bash, &empty).unwrap(), Err(Stale));
}

#[test]
fn path_patterns_are_read_as_the_platform_names_files() {
    let target = json!({ "kind": "path" });
    let ask = |value, pattern, platform| {
        let (value, pattern) = evaluate::target_question(&target, value, pattern, platform);
        (value.into_owned(), pattern.into_owned())
    };
    assert_eq!(
        ask("secrets/a", r"secrets\**", Platform::Windows).1,
        "secrets/**"
    );
    assert_eq!(ask("a", r"\[x]", Platform::Linux).1, r"\[x]");
    // A decomposed name on disk, a composed one in the rule.
    let (value, pattern) = ask("cafe\u{301}/a", "caf\u{e9}/**", Platform::MacOs);
    assert_eq!(value, "caf\u{e9}/a");
    assert_eq!(pattern, "caf\u{e9}/**");
    let command = json!({ "kind": "resource" });
    let (_, pattern) = evaluate::target_question(&command, "x", r"a\b", Platform::Windows);
    assert_eq!(pattern, r"a\b");
}

#[test]
fn another_spelling_of_a_file_is_ambiguous() {
    let windows = |path, rooted| request::ambiguous_spelling(path, rooted, Platform::Windows);
    for path in [
        r"C:\p\secret.env::$DATA",
        r"C:\p\secret.env.",
        r"C:\p\dir \a",
        r"\\.\C:\p\a",
        r"\\?\Volume{1}\a",
    ] {
        assert!(windows(path, true), "{path}");
    }
    assert!(windows(r"\\localhost\C$\p\a", false));
    assert!(windows(r"\\?\UNC\localhost\C$\p\a", false));
    for path in [r"C:\p\.env", r"\\?\C:\p\a", "C:/p/a"] {
        assert!(!windows(path, false), "{path}");
    }
    // A project that is on a share is inside its root.
    assert!(!windows(r"\\server\share\a", true));
    let mac = |path, rooted| request::ambiguous_spelling(path, rooted, Platform::MacOs);
    assert!(mac("/System/Volumes/Data/Users/me/p/a", false));
    assert!(!mac("/Users/me/p/a.", false));
    assert!(!request::ambiguous_spelling(
        "/a:b.",
        false,
        Platform::Linux
    ));
}

#[test]
fn an_ambiguous_path_asks_when_path_rules_restrict() {
    let catalog = Catalog::new().unwrap();
    let host = host();
    let root = std::env::temp_dir().join(format!("nerve-policy-spelling-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let roots = PermissionRoots {
        project: root.clone(),
        nerve_home: root.join("home"),
        nerve_data: root.join("data"),
        plans: root.join("plans"),
    };
    let mut request = normalize_request(
        &catalog,
        &host,
        NormalizeInput {
            tool_name: "write",
            args: json!({ "path": "notes.txt", "content": "x" }),
            roots: &roots,
            cwd: None,
            project_id: None,
            conversation_id: "c".to_owned(),
            tool_scope: None,
            argument_risk: None,
        },
    )
    .unwrap();
    let decide = |request: &PermissionRequest, deny: bool| {
        let deny_rule = rules(&json!([{
            "id": "no-env", "enabled": true, "priority": 500, "enforcement": "overridable",
            "when": { "targets": { "quantifier": "any",
                "matcher": { "kind": "path", "root": "project", "pattern": "*.env" } } },
            "decision": "deny"
        }]));
        let selected = built_in_rule_set("autonomous").unwrap();
        let overlay = nerve_contracts::PermissionOverlay {
            rule_set_id: selected.id.clone(),
            rules: deny_rule,
        };
        let mut input = ComposeInput::new(selected);
        input.project_overlay = deny.then_some(&overlay);
        let policy = compose(input).unwrap();
        let prepared = prepare(&host, &policy, &[request]).unwrap();
        evaluate(&policy, request, &prepared)
            .unwrap()
            .unwrap()
            .decision
    };
    assert_eq!(decide(&request, true), PermissionDecision::Allow);
    request.ambiguous_path = true;
    assert_eq!(decide(&request, false), PermissionDecision::Allow);
    assert_eq!(decide(&request, true), PermissionDecision::Prompt);
    std::fs::remove_dir_all(&root).unwrap();
}
