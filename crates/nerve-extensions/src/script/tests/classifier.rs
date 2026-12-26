use super::*;
use crate::script::result_expressions;
use std::collections::{HashMap, HashSet};

/// The old server's method table, its answers to literal checks and its results for
/// every script (`fixtures/scan-corpus.json`).
#[derive(Deserialize)]
struct Corpus {
    globals: HashSet<String>,
    methods: HashMap<String, ScanMethod>,
    checks: HashMap<String, Option<Vec<ScannedCall>>>,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    code: String,
    scan: ScriptClassification,
    rewrites: Vec<String>,
}

#[async_trait]
impl ScanRegistry for Corpus {
    fn is_global(&self, name: &str) -> bool {
        self.globals.contains(name)
    }

    fn method(&self, name: &str) -> Option<ScanMethod> {
        self.methods.get(name).cloned()
    }

    async fn operation_checks(&self, name: &str, args: Vec<Value>) -> Option<Vec<ScannedCall>> {
        let key = format!("{name} {}", Value::Array(args));
        self.checks
            .get(&key)
            .unwrap_or_else(|| panic!("the old server never checked {key}"))
            .clone()
    }
}

#[tokio::test]
async fn scan_and_rewrite_equal_the_old_server() {
    let corpus: Corpus = serde_json::from_str(include_str!("fixtures/scan-corpus.json")).unwrap();
    assert!(corpus.cases.len() > 150);
    let mut differences = Vec::new();
    for case in &corpus.cases {
        let scan = classify_script(&case.code, &corpus).await;
        if scan != case.scan {
            differences.push(format!(
                "{:?}\n  old {:?}\n  new {scan:?}",
                case.code, case.scan
            ));
        }
        let rewrites = result_expressions(&case.code);
        if rewrites != case.rewrites {
            differences.push(format!(
                "{:?}\n  old {:?}\n  new {rewrites:?}",
                case.code, case.rewrites
            ));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[tokio::test]
async fn a_call_without_code_is_destructive() {
    let corpus: Corpus = serde_json::from_str(include_str!("fixtures/scan-corpus.json")).unwrap();
    let scan = classify_arguments(&serde_json::json!({ "code": 1 }), &corpus).await;
    assert_eq!(
        (scan.risk, scan.admissible),
        (ScriptRisk::Destructive, false)
    );
}

#[test]
fn an_escaped_non_ascii_character_is_read() {
    let tokens = tokenize(r"'\é'", SlashAfterCloser::Division);
    assert_eq!(tokens[0].text, "é");
}
