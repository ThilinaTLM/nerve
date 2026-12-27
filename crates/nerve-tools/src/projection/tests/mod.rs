//! Parity with the TypeScript projection (expected values in `tests/golden/projection.json`).

use nerve_compat::json::canonical_by_locale;
use nerve_contracts::AgentResultProfileId;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::*;

fn golden() -> Value {
    serde_json::from_str(include_str!("../../../tests/golden/projection.json")).unwrap()
}

fn expand(value: &Value) -> Value {
    match value {
        Value::Array(values) => values.iter().map(expand).collect(),
        Value::Object(map) => {
            if let Some(spec) = map.get("$lines") {
                let template = spec[0].as_str().unwrap();
                let lines: Vec<String> = (1..=spec[1].as_u64().unwrap())
                    .map(|i| template.replace("{i}", &i.to_string()))
                    .collect();
                return lines.join("\n").into();
            }
            if let Some(spec) = map.get("$list") {
                let template = spec[0].to_string();
                return (1..=spec[1].as_u64().unwrap())
                    .map(|i| {
                        serde_json::from_str::<Value>(&template.replace("{i}", &i.to_string()))
                            .unwrap()
                    })
                    .collect();
            }
            Value::Object(map.iter().map(|(k, v)| (k.clone(), expand(v))).collect())
        }
        other => other.clone(),
    }
}

fn digest(text: &str) -> Value {
    if nerve_compat::utf16::len(text) <= 600 {
        return text.into();
    }
    let sha: String = Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let len = nerve_compat::utf16::len(text) as i64;
    json!({
        "bytes": text.len(),
        "sha256": sha,
        "head": nerve_compat::utf16::slice(text, 0, Some(120)),
        "tail": nerve_compat::utf16::slice(text, len - 240, None),
    })
}

fn same(actual: &Value, expected: &Value, what: &str) {
    assert_eq!(
        canonical_by_locale(actual),
        canonical_by_locale(expected),
        "{what}"
    );
}

#[test]
fn projections_match_typescript() {
    for (index, case) in golden()["projections"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        let mut input: Map<String, Value> = case["input"].as_object().unwrap().clone();
        let kind = input.remove("policy");
        let context: Context = serde_json::from_value(expand(&Value::Object(input))).unwrap();
        let definition = kind.as_ref().map(|kind| match kind.as_str().unwrap() {
            "search" => json!({ "profile": "search_summaries", "overflow": "item_aware" }),
            _ => json!({ "profile": "network_prose", "overflow": "head" }),
        });
        let policy = Policy::resolve(&context.tool_name, definition.as_ref());
        let projected = project(&context, policy);
        let blocks: Vec<Value> = projected
            .blocks
            .iter()
            .map(|block| match block {
                Block::Text { text } => json!({ "type": "text", "text": digest(text) }),
                image => serde_json::to_value(image).unwrap(),
            })
            .collect();
        let what = format!("case {index}: {}", case["input"]);
        same(&Value::from(blocks), &case["blocks"], &what);
        same(
            &serde_json::to_value(&projected.snapshot).unwrap(),
            &case["snapshot"],
            &what,
        );
    }
}

fn check_text(projected: &ProjectedText, case: &Value) {
    let what = case["input"].to_string();
    same(&digest(&projected.text), &case["text"], &what);
    same(
        &serde_json::to_value(&projected.snapshot).unwrap(),
        &case["snapshot"],
        &what,
    );
}

#[tokio::test]
async fn process_output_matches_typescript() {
    for case in golden()["process"].as_array().unwrap() {
        let input = expand(&case["input"]);
        let text = |key: &str| input[key].as_str().map(str::to_owned);
        let projected = process_output(ProcessOutput {
            stdout: text("stdout"),
            stderr: text("stderr"),
            output: text("output"),
            status: text("status"),
            exit_code: input["exitCode"].as_i64(),
            capture_truncated: input["captureTruncated"] == true,
            page: input.get("page").map(|page| Page {
                offset: page["offset"].as_i64(),
                limit: page["limit"].as_i64(),
            }),
            ..ProcessOutput::default()
        })
        .await
        .unwrap();
        check_text(&projected, case);
    }
}

#[test]
fn script_text_matches_typescript() {
    for case in golden()["scripts"].as_array().unwrap() {
        let input = expand(&case["input"]);
        let output = input["output"].as_str().unwrap();
        let file = |key: &str| {
            input[key].as_str().map(|path| RecoveryText {
                path: path.to_owned(),
                bytes: output.len() as u64,
            })
        };
        let projected = process_text(ProcessTextInput {
            header: input["header"].as_str().unwrap(),
            inline: input["inline"].as_str().unwrap(),
            output,
            combined: file("combined"),
            stdout: file("stdout"),
            stderr: None,
            profile: AgentResultProfileId::ScriptOutput,
        });
        check_text(&projected, case);
    }
}

#[test]
fn user_projections_match_typescript() {
    let golden: Value =
        serde_json::from_str(include_str!("../../../tests/golden/user-projection.json")).unwrap();
    for (index, case) in golden.as_array().unwrap().iter().enumerate() {
        let input = expand(&case["input"]);
        let args = input["args"].as_object().cloned().unwrap_or_default();
        let projection = user_projection(input["tool"].as_str().unwrap(), &args, &input["result"]);
        same(
            &projection,
            &case["projection"],
            &format!("case {index}: {}", case["input"]),
        );
    }
}
