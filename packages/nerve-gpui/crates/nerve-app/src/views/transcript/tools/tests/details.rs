use nerve_client::contracts::ToolCallGetDetailsResultAgentProjectionItem as Projection;

use super::*;

#[test]
fn agent_preview_joins_text_blocks_and_skips_images() {
    let items = vec![
        Projection::Text {
            text: "one".into(),
            text_signature: None,
        },
        Projection::Image {
            asset_id: "asset_1".into(),
            mime_type: "image/png".into(),
        },
        Projection::Text {
            text: "two".into(),
            text_signature: None,
        },
    ];
    assert_eq!(agent_preview_text(&items), "one\n\ntwo");
}
