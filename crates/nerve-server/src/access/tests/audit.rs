use nerve_contracts::AccessAuditEventType;

use super::*;

fn event(type_: AccessAuditEventType, at: f64) -> AccessAuditEvent {
    AccessAuditEvent {
        at,
        type_,
        device_id: None,
        device_name: None,
        ip: None,
        user_agent: None,
        detail: None,
    }
}

#[tokio::test]
async fn clearing_leaves_only_an_entry_naming_who_cleared_the_trail() {
    let dir = tempfile::tempdir().unwrap();
    let log = AuditLog::new(dir.path().join("logs/access-audit.jsonl"));
    log.record(event(AccessAuditEventType::Pair, 1.0)).await;
    log.record(event(AccessAuditEventType::Failed, 2.0)).await;
    let mut cleared = event(AccessAuditEventType::Cleared, 3.0);
    cleared.device_id = Some("d1".into());
    cleared.device_name = Some("Laptop".into());
    log.clear(cleared).await;

    let events = log.recent(100).await;
    assert_eq!(events.len(), 1);
    assert!(matches!(events[0].type_, AccessAuditEventType::Cleared));
    assert_eq!(events[0].device_id.as_deref(), Some("d1"));
    assert_eq!(events[0].device_name.as_deref(), Some("Laptop"));
}
