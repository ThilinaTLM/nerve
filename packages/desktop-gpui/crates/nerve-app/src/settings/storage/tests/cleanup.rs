use serde_json::json;

use super::*;

#[test]
fn a_rows_cleanup_selects_only_its_target() {
    for target in TARGETS {
        assert_eq!(
            Selection::only(target).targets().collect::<Vec<_>>(),
            [target]
        );
    }
    assert_eq!(
        Selection::only(Target::CrashReports).request(),
        Some(json!({ "clearCrashReports": true }))
    );
}

#[test]
fn the_recommended_set_never_touches_conversations() {
    assert_eq!(
        Selection::recommended().request(),
        Some(json!({
            "logsOlderThanDays": 14, "truncateEventLog": true,
            "clearCrashReports": true, "clearCache": true, "clearTmp": true,
        }))
    );
    assert_eq!(Selection::empty().request(), None);
}

#[test]
fn an_invalid_age_blocks_the_request_only_while_it_is_used() {
    let mut selection = Selection::only(Target::Conversations);
    for typed in ["0", "3651", "1.5", "", "-3"] {
        selection.conversation_days = typed.into();
        assert!(selection.error().is_some(), "{typed}");
        assert_eq!(selection.request(), None);
    }
    selection.toggle(Target::Conversations);
    selection.toggle(Target::Cache);
    assert_eq!(selection.request(), Some(json!({ "clearCache": true })));
    // "Select all" falls back to the default age for an invalid one.
    assert_eq!(selection.all().conversation_days, "30");
}

#[test]
fn the_footprint_is_an_upper_bound_when_any_estimate_is() {
    let usage: Vec<StorageCleanupTargetUsage> = serde_json::from_value(json!([
        { "target": "cache", "bytes": 4096, "itemCount": 2, "estimate": "exact" },
        { "target": "tmp", "bytes": 10, "itemCount": 1, "estimate": "upTo" },
    ]))
    .unwrap();
    assert_eq!(
        Selection::only(Target::Cache).footprint(&usage),
        (4096, false)
    );
    assert_eq!(Selection::recommended().footprint(&usage), (4106, true));
}
