use super::*;
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

fn env(registry: Arc<Registry>, availability: &Value) -> Arc<RunEnv> {
    let availability = availability
        .as_object()
        .into_iter()
        .flatten()
        .map(|(id, state)| {
            let flag = |key: &str| state[key].as_bool().unwrap_or(false);
            let text = |key: &str| state[key].as_str().unwrap_or_default().to_string();
            (
                id.clone(),
                Availability {
                    configured: flag("configured"),
                    available: flag("available"),
                    reason: text("reason"),
                    fix: text("fix"),
                },
            )
        })
        .collect();
    RunEnv::new(
        RunHost {
            cwd: PathBuf::from("/work"),
            conversation_dir: None,
            availability,
            ports: Default::default(),
        },
        registry,
        CancellationToken::new(),
    )
}

#[test]
fn the_namespaces_come_in_the_old_order() {
    let order: Vec<String> = serde_json::from_value(fixture()["order"].clone()).unwrap();
    let ids: Vec<String> = builtin_registry()
        .namespaces
        .iter()
        .map(|n| n.id.clone())
        .collect();
    assert_eq!(ids, order);
}

#[test]
fn the_tool_description_equals_the_old_one() {
    let registry = builtin_registry();
    for case in fixture()["descriptions"].as_array().unwrap() {
        let configured: Vec<String> = serde_json::from_value(case["namespaces"].clone()).unwrap();
        assert_eq!(
            description(&configured, &registry).unwrap(),
            case["text"].as_str().unwrap()
        );
    }
}

#[tokio::test]
async fn sdk_calls_answer_as_the_old_server() {
    let registry = builtin_registry();
    let mut differences = Vec::new();
    for call in fixture()["calls"].as_array().unwrap() {
        let name = call["name"].as_str().unwrap();
        let args = call["args"].as_array().unwrap().clone();
        let env = env(registry.clone(), &call["availability"]);
        let method = registry.find(name).unwrap();
        let result = match method.handler.prepare(args.clone(), &env).await {
            Ok(prepared) => prepared.run.await,
            Err(error) => Err(error),
        };
        let (got, want) = match result {
            Ok(out) => (out, call["out"].clone()),
            Err(error) => (Value::String(error.message), call["error"].clone()),
        };
        if got != want {
            differences.push(format!(
                "{name} {args:?}\n  old: {}\n  new: {}",
                first_difference(&want, &got),
                first_difference(&got, &want)
            ));
        }
    }
    assert!(
        differences.is_empty(),
        "{} differ\n{}",
        differences.len(),
        differences[..differences.len().min(6)].join("\n")
    );
}

/// The text from shortly before where the two part.
fn first_difference(shown: &Value, other: &Value) -> String {
    let text = |v: &Value| v.as_str().unwrap_or("<none>").chars().collect::<Vec<_>>();
    let (shown, other) = (text(shown), text(other));
    let same = shown.iter().zip(&other).take_while(|(a, b)| a == b).count();
    shown
        .iter()
        .skip(same.saturating_sub(40))
        .take(160)
        .collect()
}
