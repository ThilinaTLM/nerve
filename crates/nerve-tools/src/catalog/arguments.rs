use nerve_compat::json::WholeNumber as _;
use serde_json::{Value, json};

use super::ToolDefinition;
use crate::compat_js::{JsError, PolicyHost, SchemaError};

const MAX_REPORTED_ERRORS: usize = 5;

/// The one normalization step before validation: `ask_user`'s single-question form
/// `{question, ...}` becomes `{questions: [{id: "answer", ...}]}`.
pub fn normalize_arguments(definition: &ToolDefinition, raw: Value) -> Value {
    match raw {
        Value::Object(mut request)
            if definition.name == "ask_user"
                && !request.contains_key("questions")
                && request.get("question").is_some_and(Value::is_string) =>
        {
            request.insert("id".to_owned(), "answer".into());
            json!({ "questions": [request] })
        }
        other => other,
    }
}

fn max_items(schema: &Value) -> Option<usize> {
    schema["maxItems"].whole_u64().map(|max| max as usize)
}

/// Replaces the schema text when an `ask_user` call goes over the question or option cap.
fn ask_user_errors(definition: &ToolDefinition, args: &Value) -> Option<String> {
    let schema: Value = serde_json::from_str(definition.parameters.get()).ok()?;
    let questions = args.get("questions")?.as_array()?;
    let schema = &schema["properties"]["questions"];
    let max_questions = max_items(schema)?;
    if questions.len() > max_questions {
        return Some(format!(
            "Too many questions: {} given, limit {max_questions} per call. Nothing was shown to the user. Split them across several calls, most important first, and keep every question.",
            questions.len()
        ));
    }
    let max_options = max_items(&schema["items"]["properties"]["options"])?;
    questions.iter().enumerate().find_map(|(index, question)| {
        let options = question.get("options")?.as_array()?;
        (options.len() > max_options).then(|| {
            format!(
                "Question {} has {} options, limit {max_options}. Nothing was shown to the user. Merge similar options; the user can write free text for anything unlisted.",
                index + 1,
                options.len()
            )
        })
    })
}

fn field_name(path: Option<&str>) -> String {
    let path = path.unwrap_or_default();
    path.strip_prefix('/').unwrap_or(path).replace('/', ".")
}

fn describe(errors: &[SchemaError]) -> Vec<String> {
    let mut parts = Vec::new();
    for error in errors {
        let field = field_name(error.instance_path.as_deref());
        if error.keyword.as_deref() == Some("required") {
            for name in error.required_properties.iter().flatten() {
                let full = match field.as_str() {
                    "" => name.clone(),
                    parent => format!("{parent}.{name}"),
                };
                parts.push(format!("missing required \"{full}\""));
            }
        } else if field.is_empty() {
            parts.push(
                error
                    .message
                    .clone()
                    .unwrap_or_else(|| "invalid".to_owned()),
            );
        } else {
            let message = error.message.as_deref().unwrap_or("undefined");
            parts.push(format!("\"{field}\": {message}"));
        }
    }
    parts
}

/// Field-level schema errors of (already normalized) arguments, or `None` when they are
/// valid. Example: `edit: missing required "path"; "edits": must have at least 1 item`.
pub fn argument_errors(
    host: &PolicyHost,
    definition: &ToolDefinition,
    args: &Value,
) -> Result<Option<String>, JsError> {
    let text = nerve_compat::json::stringify_value(args);
    let Some(errors) = host.check_arguments(definition.parameters.get(), &text)? else {
        return Ok(None);
    };
    if definition.name == "ask_user"
        && let Some(custom) = ask_user_errors(definition, args)
    {
        return Ok(Some(custom));
    }
    let parts = describe(&errors);
    let mut shown = parts[..parts.len().min(MAX_REPORTED_ERRORS)].join("; ");
    if shown.is_empty() {
        shown = "invalid arguments".to_owned();
    }
    let more = match parts.len().checked_sub(MAX_REPORTED_ERRORS) {
        Some(more) if more > 0 => format!(" (+{more} more)"),
        _ => String::new(),
    };
    let empty = args.as_object().is_some_and(serde_json::Map::is_empty)
        || args.as_array().is_some_and(Vec::is_empty);
    let hint = if empty {
        " The tool arguments were empty; the model may have sent no arguments or they could not be parsed."
    } else {
        ""
    };
    Ok(Some(format!("{}: {shown}{more}.{hint}", definition.name)))
}
