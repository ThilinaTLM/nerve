use serde_json::json;

use super::*;

#[test]
fn keeps_unknown_fields_and_drops_the_old_variant() {
    let merged = merge_preserving_unknown(
        &json!({"a": {"x": 1, "list": [1, 2]}, "engine": {"provider": "local", "pack": "p"}}),
        &json!({"a": {"list": [3]}, "engine": {"provider": "openai", "model": "m"}}),
    );
    assert_eq!(
        merged,
        json!({"a": {"x": 1, "list": [3]}, "engine": {"provider": "openai", "model": "m"}})
    );
    assert_eq!(
        merge_parsed_with_raw(
            &json!({"list": [{"a": 1, "extra": 2}, {"a": 3}]}),
            &json!({"list": [{"a": 9}]})
        ),
        json!({"list": [{"a": 9, "extra": 2}]})
    );
}
