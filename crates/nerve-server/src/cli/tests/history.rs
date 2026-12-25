use super::*;

#[test]
fn reasons_hold_no_stored_values() {
    assert_eq!(
        without_content(r#"invalid type: string "a \"secret\"", expected u64"#),
        r#"invalid type: string "…", expected u64"#
    );
    assert_eq!(
        without_content("unknown variant `secret`, expected `a`; missing field `text`"),
        "unknown variant `…`, expected `a`; missing field `text`"
    );
}
