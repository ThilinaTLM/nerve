use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Answers from the first byte: `c` changes, `j` is a jpeg, `x` fails, else png as is.
#[derive(Default)]
struct Codec {
    calls: AtomicUsize,
}

impl ImageCodec for Codec {
    fn prepare<'a>(&'a self, bytes: &'a [u8], _: &'a ImagePolicy) -> CodecFuture<'a> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let answer = |mime: &str, changed| {
            Ok(PreparedImage {
                data: b"small".to_vec(),
                mime_type: mime.to_owned(),
                changed,
            })
        };
        let result = match bytes.first() {
            Some(b'c') => answer("image/jpeg", true),
            Some(b'j') => answer("image/jpeg", false),
            Some(b'x') => Err("e".repeat(300)),
            _ => answer("image/png", false),
        };
        Box::pin(async { result })
    }
}

fn preparer() -> (Arc<Codec>, ImagePreparer) {
    let codec = Arc::new(Codec::default());
    (codec.clone(), ImagePreparer::new(codec))
}

fn image(bytes: &[u8], mime_type: &str) -> Value {
    json!({ "type": "image", "data": base64::encode(bytes), "mimeType": mime_type, "extra": 1 })
}

fn user(content: Vec<Value>) -> Value {
    json!({ "role": "user", "content": content, "timestamp": 1 })
}

#[tokio::test]
async fn only_user_and_tool_result_images_are_prepared_and_results_are_cached() {
    let (codec, preparer) = preparer();
    let messages = vec![
        json!({ "role": "user", "content": "text" }),
        json!({ "role": "assistant", "content": [image(b"c", "image/png")] }),
        user(vec![image(b"c", "image/png"), image(b"ok", "image/png")]),
        json!({ "role": "toolResult", "content": [image(b"j", "image/jpg"), image(b"j", "text/x")] }),
    ];
    let out = preparer
        .prepare(messages.clone(), "anthropic-messages", "claude")
        .await;
    assert_eq!(out[..2], messages[..2]);
    assert_eq!(
        out[2]["content"][0],
        json!({ "type": "image", "data": base64::encode(b"small"), "mimeType": "image/jpeg" })
    );
    assert_eq!(out[2]["content"][1], messages[2]["content"][1]);
    assert_eq!(out[3]["content"][0], messages[3]["content"][0]);
    // The cache key is the data: the second jpeg reuses the first one's outcome.
    assert_eq!(out[3]["content"][1]["mimeType"], "text/x");
    assert_eq!(codec.calls.load(Ordering::SeqCst), 3);
    preparer
        .prepare(messages, "anthropic-messages", "claude")
        .await;
    assert_eq!(codec.calls.load(Ordering::SeqCst), 3);
}

#[tokio::test]
async fn a_wrong_declared_type_is_relabelled_and_other_members_stay() {
    let (_, preparer) = preparer();
    let out = preparer
        .prepare(
            vec![user(vec![image(b"j", "image/png")])],
            "openai-responses",
            "gpt",
        )
        .await;
    let block = &out[0]["content"][0];
    assert_eq!(block["mimeType"], "image/jpeg");
    assert_eq!(block["extra"], 1);
}

#[tokio::test]
async fn a_failed_image_becomes_the_placeholder() {
    let (_, preparer) = preparer();
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png.extend([0, 0, 0, 13]);
    png.extend(b"IHDR");
    png.extend(640u32.to_be_bytes());
    png.extend(480u32.to_be_bytes());
    let mut broken = png.clone();
    broken[0] = b'x';
    let out = preparer
        .prepare(
            vec![user(vec![image(&broken, &"m".repeat(120))])],
            "mystery",
            "model",
        )
        .await;
    assert_eq!(
        out[0]["content"][0],
        json!({
            "type": "text",
            "text": format!(
                "[Image omitted: could not be prepared for this model ({}): {}]",
                "m".repeat(100),
                "e".repeat(200)
            ),
        })
    );
    assert_eq!(
        omitted_text(&base64::encode(&png), "image/png", "bad"),
        "[Image omitted: could not be prepared for this model (640x480 image/png): bad]"
    );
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
    assert_eq!(dimensions(b"GIF89a"), None);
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
