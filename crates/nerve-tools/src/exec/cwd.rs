//! The `cwd` argument of the process tools.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::path::resolve_native_path;
use crate::ToolError;

pub fn resolve_command_cwd(base: &Path, value: Option<&Value>) -> Result<PathBuf, ToolError> {
    let Some(value) = value else {
        return Ok(base.to_path_buf());
    };
    let invalid =
        |message: String, details| ToolError::coded("INVALID_ARGUMENT", message, details, false);
    let Some(input) = value
        .as_str()
        .filter(|v| !nerve_compat::text::trim(v).is_empty())
    else {
        return Err(invalid(
            "Tool argument 'cwd' must be a non-empty string.".to_owned(),
            json!({ "argument": "cwd" }),
        ));
    };
    let cwd = resolve_native_path(base, input);
    let shown = cwd.to_string_lossy().into_owned();
    let details = json!({ "argument": "cwd", "cwd": shown });
    match std::fs::metadata(&cwd) {
        Err(_) => Err(invalid(
            format!("cwd not found: {shown}. Create it with mkdir -p in the command."),
            details,
        )),
        Ok(info) if !info.is_dir() => {
            Err(invalid(format!("cwd is not a directory: {shown}"), details))
        }
        Ok(_) => Ok(cwd),
    }
}
