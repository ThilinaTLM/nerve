use serde_json::json;

use super::*;

#[test]
fn the_agents_text_joins_text_blocks_and_skips_images() {
    let text = |text: &str| Projection::Text {
        text: text.into(),
        text_signature: None,
    };
    let image = Projection::Image {
        asset_id: "asset_1".into(),
        mime_type: "image/png".into(),
    };
    assert_eq!(agent_text(&[text("one"), image, text("two")]), "one\n\ntwo");
}

#[test]
fn only_files_the_result_names_belong_to_the_call() {
    let details = json!({"outputFiles": {"combined": "/a/output.txt"}, "exitCode": 0});
    assert!(names_file(&details, "/a/output.txt"));
    assert!(!names_file(&details, "/etc/passwd"));
}
