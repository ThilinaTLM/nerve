use serde_json::json;

use super::*;

#[test]
fn rows_are_bounded_and_validated_and_bodies_left_out() {
    let row = |number: serde_json::Value, url: &str, updated: &str| {
        json!({
            "number": number, "title": "t".repeat(1200), "url": url, "state": "OPEN",
            "updatedAt": updated, "author": { "login": "a" }, "body": "secret",
        })
    };
    let good = row(
        json!(3),
        "https://github.com/o/r/issues/3",
        "2026-01-02T03:04:05Z",
    );
    let many = serde_json::to_string(&vec![good; 120]).expect("json");
    let issues = parse_issues(&many).expect("issues");
    assert_eq!(issues.len(), 100);
    assert_eq!(issues[0].title.len(), 1000);
    assert_eq!(issues[0].author.as_deref(), Some("a"));
    for bad in [
        row(json!(0), "https://x", "2026-01-01T00:00:00Z"),
        row(json!(1.5), "https://x", "2026-01-01T00:00:00Z"),
        row(json!(1), "http://x", "2026-01-01T00:00:00Z"),
        row(json!(1), "https://x", "yesterday"),
    ] {
        assert!(parse_issues(&format!("[{bad}]")).is_none(), "{bad}");
    }
    assert!(parse_issues("{}").is_none());
}
