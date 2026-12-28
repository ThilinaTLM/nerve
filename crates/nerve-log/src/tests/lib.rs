use std::sync::{Arc, Mutex};

use super::*;

/// One test, because a process has one logger.
#[test]
fn layers_get_the_records_they_ask_for_from_both_macros() {
    let seen: Arc<Mutex<Vec<Record>>> = Arc::default();
    let everything: Arc<Mutex<Vec<Record>>> = Arc::default();
    let (own, all) = (seen.clone(), everything.clone());
    install(vec![
        records(
            tracing::Level::WARN,
            |_, target| is_nerve(target),
            move |record| own.lock().unwrap().push(record),
        ),
        records(
            tracing::Level::INFO,
            |_, _| true,
            move |record| all.lock().unwrap().push(record),
        ),
    ]);
    // Trace records of dependencies are dropped before they are built.
    assert_eq!(log::max_level(), log::LevelFilter::Info);

    tracing::warn!(conversation_id = "conv_1", duration_ms = 5, "slow {}", 1);
    tracing::info!("not a warning");
    log::warn!(target: "nerve_protocol::session", "bridged");
    log::warn!(target: "symphonia_core::formats", "junk");

    let mut seen = std::mem::take(&mut *seen.lock().unwrap());
    let targets: Vec<_> = seen.iter().map(|record| record.target.as_str()).collect();
    assert_eq!(targets, ["nerve_log::tests", "nerve_protocol::session"]);
    assert_eq!(seen[1].component(), "session");
    assert_eq!(seen[1].to_string(), "bridged");
    assert_eq!(seen[0].message, "slow 1");
    assert_eq!(seen[0].take("conversation_id").as_deref(), Some("conv_1"));
    assert_eq!(seen[0].take_number("duration_ms"), Some(5.));
    assert!(seen[0].fields.is_empty());
    assert_eq!(everything.lock().unwrap().len(), 4);
}
