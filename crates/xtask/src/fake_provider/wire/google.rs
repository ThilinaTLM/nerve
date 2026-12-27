//! Google Generative AI `streamGenerateContent`.

use serde_json::{Value, json};

use super::Stream;
use crate::fake_provider::script::Reply;

pub fn encode(model: &str, reply: &Reply) -> Stream {
    let mut stream = Stream::default();
    let chunk = |part: Value| {
        json!({ "candidates": [{ "index": 0, "content": { "role": "model", "parts": [part] } }],
            "modelVersion": model, "responseId": "resp_fake" })
    };
    for thinking in &reply.thinking {
        stream.data(chunk(json!({ "text": thinking, "thought": true })));
        stream.delta_sent();
    }
    for text in &reply.text {
        stream.data(chunk(json!({ "text": text })));
        stream.delta_sent();
    }
    for call in &reply.tool_calls {
        stream.data(chunk(
            json!({ "functionCall": { "id": call.id, "name": call.name, "args": call.args } }),
        ));
        stream.delta_sent();
    }
    if let Some(error) = &reply.stream_error {
        stream.data(json!({ "error": { "code": 503, "message": error, "status": "UNAVAILABLE" } }));
        return stream;
    }
    let usage = reply.usage;
    let finish = if reply.stop_reason() == "length" {
        "MAX_TOKENS"
    } else {
        "STOP"
    };
    stream.data(json!({
        "candidates": [{ "index": 0, "content": { "role": "model", "parts": [] }, "finishReason": finish }],
        "usageMetadata": { "promptTokenCount": usage.input, "candidatesTokenCount": usage.output,
            "totalTokenCount": usage.input + usage.output,
            "cachedContentTokenCount": usage.cached },
        "modelVersion": model, "responseId": "resp_fake",
    }));
    stream
}
