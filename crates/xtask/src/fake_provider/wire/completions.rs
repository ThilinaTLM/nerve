//! OpenAI Chat Completions.

use serde_json::{Value, json};

use super::Stream;
use crate::fake_provider::script::Reply;

pub fn encode(model: &str, reply: &Reply) -> Stream {
    let mut stream = Stream::default();
    let chunk = |delta: Value, finish: Value| {
        json!({
            "id": "chatcmpl-fake", "object": "chat.completion.chunk", "created": 0,
            "model": model,
            "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }],
        })
    };
    stream.data(chunk(json!({ "role": "assistant" }), Value::Null));
    for thinking in &reply.thinking {
        stream.data(chunk(json!({ "reasoning_content": thinking }), Value::Null));
        stream.delta_sent();
    }
    for text in &reply.text {
        stream.data(chunk(json!({ "content": text }), Value::Null));
        stream.delta_sent();
    }
    for (index, call) in reply.tool_calls.iter().enumerate() {
        let arguments = call.args.to_string();
        // Name first, then the arguments in two deltas.
        stream.data(chunk(
            json!({ "tool_calls": [{ "index": index, "id": call.id, "type": "function",
                "function": { "name": call.name, "arguments": "" } }] }),
            Value::Null,
        ));
        for part in halves(&arguments) {
            stream.data(chunk(
                json!({ "tool_calls": [{ "index": index, "function": { "arguments": part } }] }),
                Value::Null,
            ));
            stream.delta_sent();
        }
    }
    if let Some(error) = &reply.stream_error {
        stream.data(json!({ "error": { "message": error, "type": "server_error" } }));
        return stream;
    }
    let finish = match reply.stop_reason() {
        "tool" => "tool_calls",
        other => other,
    };
    stream.data(chunk(json!({}), json!(finish)));
    let usage = reply.usage;
    stream.data(json!({
        "id": "chatcmpl-fake", "object": "chat.completion.chunk", "created": 0,
        "model": model, "choices": [],
        "usage": {
            "prompt_tokens": usage.input, "completion_tokens": usage.output,
            "total_tokens": usage.input + usage.output,
            "prompt_tokens_details": { "cached_tokens": usage.cached },
        },
    }));
    stream.events.push("data: [DONE]\n\n".to_owned());
    stream
}

pub(super) fn halves(text: &str) -> [&str; 2] {
    let mut middle = text.len() / 2;
    while !text.is_char_boundary(middle) {
        middle += 1;
    }
    let (left, right) = text.split_at(middle);
    [left, right]
}
