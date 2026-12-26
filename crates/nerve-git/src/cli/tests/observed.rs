//! Unix only: these run shell scripts.
#![cfg(unix)]

use std::sync::{Arc, Mutex};

use super::*;
use crate::git::test_support::Fixture;

#[cfg(unix)]
#[tokio::test]
async fn clones_in_the_creation_lane_with_progress_and_an_observation() {
    let fixture = Fixture::new();
    fixture.commit();
    let source = format!("file://{}", fixture.path());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let phases = Arc::new(Mutex::new(0_usize));
    let mut ctx = GitCtx::default();
    let counter = phases.clone();
    ctx.progress = Some(Arc::new(move |_| {
        if let Ok(mut count) = counter.lock() {
            *count += 1;
        }
    }));
    let observed = seen.clone();
    let observe = move |observation: CommandObservation| {
        if let Ok(mut all) = observed.lock() {
            all.push((observation.command, observation.succeeded));
        }
    };
    let args: Vec<String> = [
        "-c",
        "core.hooksPath=/nonexistent",
        "clone",
        &source,
        "copy",
    ]
    .map(String::from)
    .to_vec();
    run_observed(
        &GitLanes::default(),
        &ctx,
        &observe,
        Program::Git,
        &fixture.root,
        &args,
        CommandOptions::default(),
    )
    .await
    .expect("clone");
    assert!(fixture.root.join("copy/tracked.txt").is_file());
    assert!(phases.lock().is_ok_and(|count| *count > 0));
    assert_eq!(
        seen.lock().map(|all| all.clone()).unwrap_or_default(),
        [("-c".to_string(), true)]
    );
}
