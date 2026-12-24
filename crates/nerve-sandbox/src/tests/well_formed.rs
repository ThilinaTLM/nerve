use super::*;

#[test]
fn replaces_only_unpaired_surrogate_escapes() {
    let same = r#"["\ud83d\ude00","\\ud800","a\nb"]"#;
    assert!(matches!(well_formed_json(same), Cow::Borrowed(_)));
    assert_eq!(
        well_formed_json(r#"["\ud800x","\udc00","\ud800\ud800\udc00","\\\ud800"]"#),
        r#"["\ufffdx","\ufffd","\ufffd\ud800\udc00","\\\ufffd"]"#
    );
}
