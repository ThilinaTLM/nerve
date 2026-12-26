use serde_json::json;

use super::*;

#[test]
fn summarises_and_explains_a_compaction() {
    let off = json!({"auto": false, "profile": "balanced"});
    assert_eq!(compaction_summary(&off), "Off");
    assert_eq!(compaction_detail(&off), "Auto-compaction is off");
    let custom = json!({"auto": true, "profile": "custom", "customTriggerPercent": 75,
        "triggerTokenLimit": 400_000});
    assert_eq!(compaction_summary(&custom), "Custom · 75% · 400k");
    assert_eq!(
        compaction_detail(&custom),
        "Compact at 75% or 400k tokens, whichever comes first, and retain about 10,000 recent tokens"
    );
}

#[test]
fn checks_a_draft_only_while_auto_compaction_is_on() {
    assert!(compaction_draft(true, "custom", "95", "").is_err());
    assert!(compaction_draft(true, "balanced", "95", "5").is_err());
    let off = compaction_draft(false, "custom", "95", "5").unwrap();
    assert_eq!(off["customTriggerPercent"], 80);
    assert_eq!(off["triggerTokenLimit"], Value::Null);
}

#[test]
fn blank_instructions_clear() {
    assert_eq!(instructions_patch(" \n"), Value::Null);
    assert_eq!(instructions_patch("a"), "a");
    assert_eq!(format_bytes(16_384), "16.0 KB");
}
