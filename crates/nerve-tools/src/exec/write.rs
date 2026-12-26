use nerve_contracts::ToolExecutionResult;
use serde_json::{Value, json};

use super::files::failed;
use super::{FileContext, atomic, path, text_result};
use crate::ToolError;

pub async fn write(context: &FileContext, args: &Value) -> Result<ToolExecutionResult, ToolError> {
    let shown = args["path"].as_str().unwrap_or_default();
    let path = path::require(&context.cwd, &args["path"])?;
    let shown = nerve_compat::text::trim(shown).to_owned();
    let Some(content) = args["content"].as_str().map(str::to_owned) else {
        return Err(ToolError::message(
            "Tool argument 'content' must be a string.",
        ));
    };
    let file = path.clone();
    context
        .files
        .run(&path, &context.cancel, move || {
            let outcome = match std::fs::metadata(&file) {
                Ok(_) => "overwritten",
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => "created",
                Err(error) => return Err(failed(&error, "stat", Some(&file))),
            };
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|error| failed(&error, "mkdir", Some(parent)))?;
            }
            atomic::write(&file, content.as_bytes())?;
            let bytes = content.len();
            let size = nerve_compat::number::format_byte_size(bytes as u64);
            let verb = if outcome == "created" {
                "Created"
            } else {
                "Overwrote"
            };
            let details = json!({
                "bytesWritten": bytes,
                "bytes": bytes,
                "outcome": outcome,
                "mutationSummary": {
                    "operation": "write",
                    "outcome": "succeeded",
                    "resources": [{ "kind": "file", "path": file.to_string_lossy() }],
                    "warnings": [],
                },
            });
            text_result(&file, format!("{verb} {shown} ({size})."), Some(details))
        })
        .await
}
