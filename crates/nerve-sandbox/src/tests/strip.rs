use super::*;
use serde_json::{Value, json};

/// Node 24.21's answers for odd inputs; `fixtures/strip-corpus.mjs` writes the file.
#[test]
fn matches_node_on_the_corpus() {
    let mut cases = 0;
    for line in include_str!("fixtures/strip-corpus.jsonl").lines() {
        let case: Value = serde_json::from_str(line).unwrap();
        let got = match strip_types(case["code"].as_str().unwrap()) {
            Ok(out) => json!({ "out": out }),
            Err(error) => json!({ "err": [error.code, error.message] }),
        };
        let want = match case.get("out") {
            Some(out) => json!({ "out": out }),
            None => json!({ "err": case["err"] }),
        };
        assert_eq!(got, want, "input {:?}", case["code"]);
        cases += 1;
    }
    assert!(cases > 60);
}

#[test]
fn an_error_names_its_line() {
    let error = strip_types("const a = 1;\n\nenum B { C }").unwrap_err();
    assert_eq!(error.line, Some(3));
}
