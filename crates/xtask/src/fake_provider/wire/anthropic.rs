//! Anthropic Messages.

use serde_json::{Value, json};

use super::Stream;
use super::completions::halves;
use crate::fake_provider::script::Reply;

pub fn encode(model: &str, reply: &Reply) -> Stream {
    let mut stream = Stream::default();
    let usage = reply.usage;
    stream.typed(json!({ "type": "message_start", "message": {
        "id": "msg_fake", "type": "message", "role": "assistant", "model": model,
        "content": [], "stop_reason": null, "stop_sequence": null,
        "usage": { "input_tokens": usage.input, "output_tokens": 0,
            "cache_read_input_tokens": usage.cached, "cache_creation_input_tokens": 0 },
    } }));
    let mut index = 0;
    let mut block = |stream: &mut Stream, start: Value, deltas: Vec<Value>| {
        stream.typed(
            json!({ "type": "content_block_start", "index": index, "content_block": start }),
        );
        for delta in deltas {
            stream.typed(json!({ "type": "content_block_delta", "index": index, "delta": delta }));
            stream.delta_sent();
        }
        stream.typed(json!({ "type": "content_block_stop", "index": index }));
        index += 1;
    };
    if !reply.thinking.is_empty() {
        let mut deltas: Vec<Value> = reply
            .thinking
            .iter()
            .map(|t| json!({ "type": "thinking_delta", "thinking": t }))
            .collect();
        deltas.push(json!({ "type": "signature_delta", "signature": "fake-signature" }));
        block(
            &mut stream,
            json!({ "type": "thinking", "thinking": "", "signature": "" }),
            deltas,
        );
    }
    if !reply.text.is_empty() {
        let deltas = reply
            .text
            .iter()
            .map(|t| json!({ "type": "text_delta", "text": t }))
            .collect();
        block(&mut stream, json!({ "type": "text", "text": "" }), deltas);
    }
    for call in &reply.tool_calls {
        let arguments = call.args.to_string();
        let deltas = halves(&arguments)
            .iter()
            .map(|part| json!({ "type": "input_json_delta", "partial_json": part }))
            .collect();
        block(
            &mut stream,
            json!({ "type": "tool_use", "id": call.id, "name": call.name, "input": {} }),
            deltas,
        );
    }
    if let Some(error) = &reply.stream_error {
        stream.typed(
            json!({ "type": "error", "error": { "type": "overloaded_error", "message": error } }),
        );
        return stream;
    }
    let stop = match reply.stop_reason() {
        "tool" => "tool_use",
        "length" => "max_tokens",
        _ => "end_turn",
    };
    stream.typed(json!({ "type": "message_delta",
        "delta": { "stop_reason": stop, "stop_sequence": null },
        "usage": { "output_tokens": usage.output } }));
    stream.typed(json!({ "type": "message_stop" }));
    stream
}
