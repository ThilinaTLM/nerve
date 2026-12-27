use super::*;
use crate::host::builtins;
use crate::quick::{Registry, RunHost};
use std::collections::BTreeMap;
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn a_built_in_method_parses_and_names_its_check() {
    let all = builtins().unwrap();
    let registry = Arc::new(Registry::new(|_| None, namespaces(&all), BTreeMap::new()).unwrap());
    let env = RunEnv::new(
        RunHost {
            cwd: "/tmp".into(),
            conversation_dir: None,
            availability: BTreeMap::new(),
            ports: Default::default(),
        },
        registry.clone(),
        CancellationToken::new(),
    );
    let method = registry.find("jira.sprints.create").expect("method");
    let args = vec![json!({ "board": 7, "name": "S1", "startDate": "2026-03-02t09:00:00z" })];
    let prepared = method.handler.prepare(args, &env).await;
    let prepared = prepared.map_err(|e| e.message).unwrap();
    let Some(NestedCheck::Operation(check)) = prepared.checks.first() else {
        panic!("an operation check");
    };
    assert_eq!(check.operation, "jira.sprints.create");

    let args = vec![json!({ "board": 7, "name": "S1", "startDate": "Q1 2026" })];
    let error = method.handler.prepare(args, &env).await.err().unwrap();
    assert!(error.message.contains("ISO date"), "{}", error.message);
}
