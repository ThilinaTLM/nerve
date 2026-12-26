//! Port of `harness/test/models/image-normalization.test.ts`.

use super::*;
use crate::test_support::{TINY_GIF, png, png_size};

fn image(bytes: &[u8], mime_type: &str) -> Value {
    json!({ "type": "image", "data": base64::encode(bytes), "mimeType": mime_type })
}

fn user(content: Vec<Value>) -> Value {
    json!({ "role": "user", "content": content, "timestamp": 1 })
}

fn output(block: &Value) -> Vec<u8> {
    base64::decode(block["data"].as_str().unwrap())
}

const ANTHROPIC: (&str, &str) = ("anthropic-messages", "claude-sonnet");

async fn prepare_for(model: (&str, &str), messages: &[Value]) -> Vec<Value> {
    ImagePreparer::default()
        .prepare(messages.to_vec(), model.0, model.1)
        .await
}

#[tokio::test]
async fn fits_a_tall_png_to_2000px_with_over_20_images() {
    let tall = image(&png(1280, 2600, false), "image/png");
    let small = image(&png(12, 8, false), "image/png");
    let messages = [
        json!({ "role": "toolResult", "toolCallId": "read", "toolName": "read",
            "content": [{ "type": "text", "text": "Read image" }, tall], "isError": false,
            "timestamp": 1 }),
        user(vec![small; 20]),
    ];
    let out = prepare_for(ANTHROPIC, &messages).await;
    assert_eq!(out[1], messages[1]);
    let block = &out[0]["content"][1];
    assert_eq!(block["mimeType"], "image/png");
    assert_eq!(png_size(&output(block)), (985, 2000));
}

#[tokio::test]
async fn relabels_an_image_whose_declared_type_does_not_match_its_bytes() {
    let mut block = image(&png(12, 8, false), "image/jpeg");
    block["extra"] = 1.into();
    let out = prepare_for(ANTHROPIC, &[user(vec![block.clone()])]).await;
    block["mimeType"] = "image/png".into();
    assert_eq!(out[0]["content"][0], block);
}

#[tokio::test]
async fn leaves_compliant_images_and_other_messages_unchanged() {
    let messages = [
        user(vec![image(&png(2600, 1800, false), "image/png")]),
        json!({ "role": "user", "content": "text" }),
        // Only user and tool result images are prepared.
        json!({ "role": "assistant", "content": [image(b"not an image", "image/png")] }),
    ];
    assert_eq!(prepare_for(ANTHROPIC, &messages).await, messages);
}

#[tokio::test]
async fn re_encodes_images_over_the_byte_limit_as_jpeg() {
    let noisy = image(&png(1200, 1200, true), "image/png");
    assert!(noisy["data"].as_str().unwrap().len() > 4_000_000);
    let model = ("openai-completions", "some-model");
    let out = prepare_for(model, &[user(vec![noisy])]).await;
    let block = &out[0]["content"][0];
    assert_eq!(block["mimeType"], "image/jpeg");
    assert!(block["data"].as_str().unwrap().len() <= 4_000_000);
}

#[tokio::test]
async fn replaces_an_undecodable_image_with_a_text_placeholder() {
    let broken = image(b"not an image at all", "image/png");
    let out = prepare_for(ANTHROPIC, &[user(vec![broken])]).await;
    let block = out[0]["content"][0].as_object().unwrap();
    assert_eq!(block.keys().collect::<Vec<_>>(), ["type", "text"]);
    let text = block["text"].as_str().unwrap();
    let start = "[Image omitted: could not be prepared for this model (image/png): ";
    assert!(text.starts_with(start) && text.ends_with(']'), "{text}");
    assert_eq!(
        omitted_text(&base64::encode(&png(640, 480, false)), "image/png", "bad"),
        "[Image omitted: could not be prepared for this model (640x480 image/png): bad]"
    );
}

#[tokio::test]
async fn converts_a_gif_for_google_and_keeps_it_for_anthropic() {
    let messages = [user(vec![image(TINY_GIF, "image/gif")])];
    let out = prepare_for(("google-generative-ai", "gemini"), &messages).await;
    let block = &out[0]["content"][0];
    assert_eq!(block["mimeType"], "image/png");
    assert_eq!(png_size(&output(block)), (1, 1));
    assert_eq!(prepare_for(ANTHROPIC, &messages).await, messages);
}

#[tokio::test]
async fn results_are_cached_per_image_and_limits() {
    let preparer = ImagePreparer::default();
    let messages = vec![user(vec![image(&png(9000, 4, false), "image/png")])];
    let (api, id) = ANTHROPIC;
    let first = preparer.prepare(messages.clone(), api, id).await;
    assert_eq!(preparer.prepare(messages.clone(), api, id).await, first);
    assert_eq!(preparer.cache.lock().unwrap().entries.len(), 1);
    preparer.prepare(messages, "openai-responses", "gpt").await;
    assert_eq!(preparer.cache.lock().unwrap().entries.len(), 2);
}

#[test]
fn reads_jpeg_and_webp_dimensions() {
    let jpeg = [
        0xff, 0xd8, 0xff, 0xe0, 0, 2, 0xff, 0xc0, 0, 7, 8, 0, 20, 0, 30,
    ];
    assert_eq!(dimensions(&jpeg), Some((30, 20)));
    let mut webp = b"RIFF\0\0\0\0WEBPVP8X".to_vec();
    webp.resize(24, 0);
    webp.extend([9, 0, 0, 4, 0, 0]);
    assert_eq!(dimensions(&webp), Some((10, 5)));
    assert_eq!(dimensions(TINY_GIF), None);
}

#[test]
fn selects_limits_per_provider_family() {
    let dimension = |api, id, count| policy_for_model(api, id, count).max_dimension;
    assert_eq!(dimension("anthropic-messages", "x", 1), 8000);
    assert_eq!(dimension("anthropic-messages", "x", 21), 2000);
    assert_eq!(
        dimension("openai-completions", "anthropic/Claude-4", 1),
        8000
    );
    assert_eq!(dimension("bedrock-converse-stream", "nova", 1), 8000);
    assert_eq!(dimension("openai-responses", "gpt", 1), 2048);
    assert_eq!(dimension("google-vertex", "gemini", 1), 4096);
    assert_eq!(
        policy_for_model("mystery", "", 1).accepted_formats,
        ["png", "jpeg", "webp"]
    );
    assert_eq!(
        policy_for_model("google-generative-ai", "", 1).max_base64_bytes,
        5_000_000
    );
}
