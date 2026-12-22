use serde_json::json;

use super::*;

#[test]
fn only_a_ready_preview_with_another_digest_is_an_update() {
    let ready = |digest: &str| json!({ "status": "ready", "preview": { "targetProfile": { "digest": digest } } });
    let applied = json!("a");
    assert!(update_of("plan", &applied, &ready("a")).is_none());
    assert_eq!(
        update_of("plan", &applied, &ready("b")).unwrap().profile,
        "plan"
    );
    // Waiting for review: nothing that could be applied.
    let refused = json!({ "status": "refresh_required", "reason": "target_untrusted" });
    assert!(update_of("plan", &applied, &refused).is_none());
}

#[test]
fn checks_run_one_at_a_time_and_old_answers_are_dropped() {
    let mut checks = Checks::default();
    checks.want("a");
    checks.want("b");
    checks.want("b");
    assert_eq!(checks.start().as_deref(), Some("a"));
    assert_eq!(checks.start(), None);
    // Changed while being asked about: ask again, and drop this answer.
    checks.want("a");
    assert!(!checks.finish());
    assert_eq!(checks.start().as_deref(), Some("b"));
    assert!(checks.finish());
    assert_eq!(checks.start().as_deref(), Some("a"));
    // Its tab closed meanwhile.
    checks.forget("a");
    assert!(!checks.finish());
    assert_eq!(checks.start(), None);
}
