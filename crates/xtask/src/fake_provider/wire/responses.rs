//! OpenAI Responses, which Azure OpenAI shares.

use serde_json::{Value, json};

use super::Stream;
use super::completions::halves;
use crate::fake_provider::script::Reply;

pub fn encode(model: &str, reply: &Reply) -> Stream {
    let mut stream = Stream::default();
    let response = |status: &str, output: &[Value]| {
        json!({ "id": "resp_fake", "object": "response", "created_at": 0, "model": model,
            "status": status, "output": output })
    };
    stream.typed(json!({ "type": "response.created", "response": response("in_progress", &[]) }));
    let mut output: Vec<Value> = Vec::new();

    if !reply.thinking.is_empty() {
        let index = output.len();
        let item = json!({ "id": "rs_fake", "type": "reasoning", "summary": [] });
        stream.typed(
            json!({ "type": "response.output_item.added", "output_index": index, "item": item }),
        );
        stream.typed(json!({ "type": "response.reasoning_summary_part.added", "item_id": "rs_fake",
            "output_index": index, "summary_index": 0, "part": { "type": "summary_text", "text": "" } }));
        for thinking in &reply.thinking {
            stream.typed(
                json!({ "type": "response.reasoning_summary_text.delta", "item_id": "rs_fake",
                "output_index": index, "summary_index": 0, "delta": thinking }),
            );
            stream.delta_sent();
        }
        let done = json!({ "id": "rs_fake", "type": "reasoning",
            "summary": [{ "type": "summary_text", "text": reply.thinking.concat() }],
            "encrypted_content": "fake-reasoning" });
        stream.typed(
            json!({ "type": "response.output_item.done", "output_index": index, "item": done }),
        );
        output.push(done);
    }

    if !reply.text.is_empty() {
        let index = output.len();
        stream.typed(
            json!({ "type": "response.output_item.added", "output_index": index,
            "item": { "id": "msg_fake", "type": "message", "role": "assistant",
                "status": "in_progress", "content": [] } }),
        );
        stream.typed(
            json!({ "type": "response.content_part.added", "item_id": "msg_fake",
            "output_index": index, "content_index": 0,
            "part": { "type": "output_text", "text": "", "annotations": [] } }),
        );
        for text in &reply.text {
            stream.typed(
                json!({ "type": "response.output_text.delta", "item_id": "msg_fake",
                "output_index": index, "content_index": 0, "delta": text }),
            );
            stream.delta_sent();
        }
        let done = json!({ "id": "msg_fake", "type": "message", "role": "assistant",
            "status": "completed",
            "content": [{ "type": "output_text", "text": reply.text.concat(), "annotations": [] }] });
        stream.typed(
            json!({ "type": "response.output_item.done", "output_index": index, "item": done }),
        );
        output.push(done);
    }

    for (number, call) in reply.tool_calls.iter().enumerate() {
        let index = output.len();
        let id = format!("fc_fake{number}");
        let arguments = call.args.to_string();
        let item = |arguments: &str| {
            json!({ "id": id, "type": "function_call", "call_id": call.id, "name": call.name,
                "arguments": arguments })
        };
        stream.typed(json!({ "type": "response.output_item.added", "output_index": index, "item": item("") }));
        for part in halves(&arguments) {
            stream.typed(
                json!({ "type": "response.function_call_arguments.delta", "item_id": id,
                "output_index": index, "delta": part }),
            );
            stream.delta_sent();
        }
        stream.typed(
            json!({ "type": "response.function_call_arguments.done", "item_id": id,
            "output_index": index, "arguments": arguments }),
        );
        stream.typed(
            json!({ "type": "response.output_item.done", "output_index": index,
            "item": item(&arguments) }),
        );
        output.push(item(&arguments));
    }

    if let Some(error) = &reply.stream_error {
        stream.typed(json!({ "type": "error", "code": "server_error", "message": error }));
        return stream;
    }
    let status = if reply.stop_reason() == "length" {
        "incomplete"
    } else {
        "completed"
    };
    let mut done = response(status, &output);
    let usage = reply.usage;
    done["usage"] = json!({
        "input_tokens": usage.input, "output_tokens": usage.output,
        "total_tokens": usage.input + usage.output,
        "input_tokens_details": { "cached_tokens": usage.cached },
        "output_tokens_details": { "reasoning_tokens": 0 },
    });
    stream.typed(json!({ "type": format!("response.{status}"), "response": done }));
    stream
}
