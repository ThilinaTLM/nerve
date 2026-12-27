use nerve_client::contracts::ServerLifecycleState;

use super::*;

fn failed(code: &str, message: &str, discardable: Vec<Discardable>) -> ServerLifecycle {
    ServerLifecycle {
        state: ServerLifecycleState::Failed,
        version: "1.2.3".into(),
        started_at: "2026-01-01".into(),
        message: "Startup failed".into(),
        progress: None,
        failure: Some(ServerLifecycleFailure {
            code: code.into(),
            message: message.into(),
            phase: Some("apply".into()),
            step: None,
            report_path: None,
            retryable: true,
            rollback_available: Some(true),
            discardable: Some(discardable),
        }),
    }
}

fn item(kind: ServerLifecycleDiscardableKind) -> Discardable {
    Discardable {
        kind,
        id: "id".into(),
        title: None,
        reason: "bad".into(),
    }
}

#[test]
fn each_failure_gets_its_screen() {
    let conversation = item(ServerLifecycleDiscardableKind::Conversation);
    let kind = |lifecycle: ServerLifecycle| FailureKind::of(&lifecycle);
    assert_eq!(
        kind(failed(
            "MIGRATION_ROLLED_BACK",
            "m",
            vec![conversation.clone()]
        )),
        FailureKind::RolledBack
    );
    assert_eq!(
        kind(failed("MIGRATION_FAILED", "m", vec![conversation])),
        FailureKind::Discardable
    );
    assert_eq!(
        kind(failed("STORAGE_FAILED", "m", vec![])),
        FailureKind::Generic
    );
    let home = |kind: &str| {
        failed(
            "HOME_UNSUPPORTED",
            &format!("[NERVE_HOME_ADMISSION:{kind}] m"),
            vec![],
        )
    };
    assert_eq!(kind(home("too_old")), FailureKind::HomeTooOld);
    assert_eq!(kind(home("manifest_invalid")), FailureKind::HomeDamaged);
}

#[test]
fn the_discard_button_counts_what_it_sets_aside() {
    let conversation = item(ServerLifecycleDiscardableKind::Conversation);
    let file = item(ServerLifecycleDiscardableKind::Configuration);
    let action = |items: &[Discardable]| DiscardPlan::new(items).action();
    assert_eq!(
        action(&[conversation.clone(), conversation.clone()]),
        "Set aside 2 conversations and continue"
    );
    assert_eq!(
        action(std::slice::from_ref(&file)),
        "Set aside 1 file and continue"
    );
    assert_eq!(action(&[conversation, file]), "Set aside and continue");
}

#[test]
fn diagnostics_leave_out_what_is_unknown() {
    assert_eq!(
        diagnostics(&failed("STORAGE_FAILED", "disk full", vec![])),
        "disk full\nCode: STORAGE_FAILED\nPhase: apply\nVersion: 1.2.3\nStarted: 2026-01-01"
    );
}
