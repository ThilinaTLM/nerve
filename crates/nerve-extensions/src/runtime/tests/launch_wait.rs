//! The reference's `launch-wait.test.ts`.

use super::*;
use crate::runtime::ports::{LaunchSelector, PreparedStart, PreparedStop};
use async_trait::async_trait;
use serde_json::json;
use std::sync::Mutex;

/// A run whose log and state are given per read; the last one repeats.
struct Runs(Mutex<(Vec<(&'static str, String)>, usize)>);

#[async_trait]
impl LaunchesAgent for Runs {
    async fn read_output(&self, _: &str) -> Result<(Value, String), SdkError> {
        let mut state = self.0.lock().unwrap();
        let (status, text) = state.0[state.1.min(state.0.len() - 1)].clone();
        state.1 += 1;
        Ok((json!({ "status": status }), text))
    }
    async fn list(&self) -> Result<Value, SdkError> {
        unimplemented!()
    }
    async fn create(&self, _: Map<String, Value>) -> Result<Value, SdkError> {
        unimplemented!()
    }
    async fn update(&self, _: &str, _: Map<String, Value>) -> Result<Value, SdkError> {
        unimplemented!()
    }
    async fn remove(&self, _: &str) -> Result<Value, SdkError> {
        unimplemented!()
    }
    async fn create_folder(&self, _: Map<String, Value>) -> Result<Value, SdkError> {
        unimplemented!()
    }
    async fn move_entry(&self, _: &str, _: Map<String, Value>) -> Result<Value, SdkError> {
        unimplemented!()
    }
    async fn prepare_start(&self, _: LaunchSelector, _: bool) -> Result<PreparedStart, SdkError> {
        unimplemented!()
    }
    async fn prepare_stop(&self, _: LaunchSelector) -> Result<PreparedStop, SdkError> {
        unimplemented!()
    }
    async fn logs(
        &self,
        _: LaunchSelector,
        _: Option<u64>,
        _: Option<u64>,
    ) -> Result<Value, SdkError> {
        unimplemented!()
    }
}

async fn wait(reads: &[(&'static str, &str)], options: Value) -> (Waited, usize) {
    let runs = Runs(Mutex::new((
        reads.iter().map(|(s, t)| (*s, t.to_string())).collect(),
        0,
    )));
    let wait = parse(options.as_object().unwrap()).unwrap().unwrap();
    let waited = wait_for_output(&runs, "run", &wait).await.unwrap();
    let count = runs.0.lock().unwrap().1;
    (waited, count)
}

#[tokio::test(start_paused = true)]
async fn waits_for_the_line_that_matches() {
    let reads = [
        ("running", "boot\n"),
        ("running", "boot\nlistening on 3000\nmore\n"),
    ];
    let (found, _) = wait(&reads, json!({ "waitFor": "on 3000" })).await;
    assert!(found.matched);
    assert_eq!(found.output, "boot\nlistening on 3000");

    let log = [("running", "axb\na.b\n")];
    let (literal, _) = wait(&log, json!({ "waitFor": "a.b" })).await;
    assert_eq!(literal.output, "axb\na.b");
    let pattern = json!({ "waitFor": { "source": "a.b", "flags": "g" } });
    assert_eq!(wait(&log, pattern).await.0.output, "axb");

    let long: String = (1..=120).map(|n| format!("l{n}\n")).collect();
    let (tail, _) = wait(&[("completed", &long)], json!({ "waitFor": "nope" })).await;
    assert_eq!(tail.output.split('\n').count(), 100);
    assert!(tail.output.ends_with("l120"));
}

#[tokio::test(start_paused = true)]
async fn an_exit_or_a_timeout_is_a_result() {
    let (exited, _) = wait(&[("failed", "boom\n")], json!({ "waitFor": "ready" })).await;
    assert!(!exited.matched);
    assert_eq!(exited.run["status"], "failed");
    let (late, reads) = wait(
        &[("running", "still booting")],
        json!({ "waitFor": "ready", "timeout": 1 }),
    )
    .await;
    assert_eq!(
        (late.matched, late.output.as_str()),
        (false, "still booting")
    );
    assert_eq!(reads, 5);
}

#[test]
fn wrong_options_name_the_valid_values() {
    for (options, part) in [
        (json!({ "waitFor": "" }), "waitFor must be"),
        (json!({ "waitFor": 3 }), "waitFor must be"),
        (
            json!({ "waitFor": { "source": "(" } }),
            "not a valid regular expression",
        ),
        (
            json!({ "waitFor": "x", "timeout": 0 }),
            "from above 0 to 600 (default 60)",
        ),
        (json!({ "timeout": 5 }), "timeout only applies with waitFor"),
    ] {
        let error = parse(options.as_object().unwrap()).unwrap_err();
        assert!(error.message.contains(part), "{}", error.message);
    }
    assert!(parse(&Map::new()).unwrap().is_none());
}
