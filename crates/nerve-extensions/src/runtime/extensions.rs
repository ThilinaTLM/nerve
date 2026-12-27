//! `extensions.*`: re-read and report installed extensions. Never grants consent.

use super::ports::ExtensionAgent;
use super::{Call, invalid, operation, port, prepared};
use crate::quick::{PreparedCall, SdkError};
use crate::script::MethodRisk;
use serde_json::Value;
use std::sync::Arc;

/// The id and the port; a missing port fails only when the call runs.
type Parsed = (String, Result<Arc<dyn ExtensionAgent>, SdkError>);

fn parse(call: &Call) -> Result<Parsed, SdkError> {
    let id = call
        .options
        .get("id")
        .and_then(Value::as_str)
        .map(nerve_compat::text::trim)
        .filter(|id| !id.is_empty());
    let Some(id) = id else {
        return Err(invalid("id must be a non-empty string."));
    };
    let agent = port(
        &call.env.host.ports.extensions,
        "manage extensions (no installed-extension catalog)",
    );
    Ok((id.to_string(), agent))
}

pub(super) fn reload(call: Call) -> Result<PreparedCall, SdkError> {
    let (id, agent) = parse(&call)?;
    // Re-reads local files and changes none; consent is untouched.
    let check = operation(
        "extensions.reload",
        vec![format!("extensions:extension/{id}")],
        MethodRisk::Read,
        format!("Reload extension {id}"),
    );
    Ok(prepared(
        vec![check],
        format!("extension {id}"),
        Box::pin(async move { agent?.reload(&id).await }),
    ))
}

pub(super) fn status(call: Call) -> Result<PreparedCall, SdkError> {
    let (id, agent) = parse(&call)?;
    Ok(prepared(
        Vec::new(),
        format!("extension {id}"),
        Box::pin(async move { agent?.status(&id).await }),
    ))
}
