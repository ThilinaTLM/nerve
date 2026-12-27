//! Conversation events as short lines.

use serde_json::Value;

const SHORT: usize = 400;

pub struct Printer {
    full: bool,
}

impl Printer {
    pub fn new(full: bool) -> Self {
        Self { full }
    }

    pub fn event(&self, event: &Value) {
        for line in lines(event, if self.full { usize::MAX } else { SHORT }) {
            println!("{line}");
        }
    }
}

/// At most `limit` characters, and how many are missing.
fn cut(text: &str, limit: usize) -> String {
    let count = text.chars().count();
    if count <= limit {
        return text.to_owned();
    }
    let kept: String = text.chars().take(limit).collect();
    format!("{kept}… [{} more characters; --full]", count - limit)
}

fn lines(event: &Value, limit: usize) -> Vec<String> {
    let payload = &event["payload"];
    let text = |value: &Value| cut(value.as_str().unwrap_or_default(), limit);
    match event["type"].as_str() {
        Some("user_message") => vec![format!("user        {}", text(&payload["text"]))],
        Some("assistant_message") => {
            let mut lines = Vec::new();
            for block in payload["content"].as_array().into_iter().flatten() {
                match block["type"].as_str() {
                    Some("text") => lines.push(format!("assistant   {}", text(&block["text"]))),
                    Some("toolCall") => lines.push(format!(
                        "call        {} {}",
                        block["name"].as_str().unwrap_or("?"),
                        cut(&block["arguments"].to_string(), limit)
                    )),
                    _ => {}
                }
            }
            if let Some(error) = payload["errorMessage"].as_str() {
                lines.push(format!("model error {}", cut(error, limit)));
            }
            lines
        }
        Some("tool_call_response") => {
            // The wire carries the preview clients draw, not the text the model got.
            let preview = &payload["userProjection"]["resultPreview"];
            let output = preview["content"]
                .as_str()
                .map_or_else(|| preview.to_string(), str::to_owned);
            vec![format!(
                "result      {} {}: {}",
                payload["toolName"].as_str().unwrap_or("?"),
                payload["outcome"].as_str().unwrap_or("?"),
                cut(&output, limit)
            )]
        }
        Some("system_event") => match payload["subtype"].as_str() {
            Some("execution_state") => match payload["transition"].as_str() {
                Some("failed" | "retrying" | "interrupted" | "cancelled") => {
                    vec![format!("execution   {}", cut(&payload.to_string(), limit))]
                }
                _ => Vec::new(),
            },
            _ => {
                let notice = payload["text"]
                    .as_str()
                    .map_or_else(|| payload.to_string(), str::to_owned);
                vec![format!("notice      {}", cut(&notice, limit))]
            }
        },
        Some(other) => vec![other.to_owned()],
        None => Vec::new(),
    }
}

#[cfg(test)]
#[path = "tests/transcript.rs"]
mod tests;
