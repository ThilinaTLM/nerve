use nerve_compat::regex::Regex;
use serde_json::{Value, json};

use super::{filled, text};
use crate::shape::Refine;

pub(crate) fn artifact_claim(claim: &mut Value, refine: &mut Refine) {
    if !filled(claim, "path") && !filled(claim, "logicalPath") {
        refine.refine("Artifact claims require a path or logicalPath.");
    }
}

pub(crate) fn validated_artifact(artifact: &mut Value, refine: &mut Refine) {
    let availability = text(artifact, "availability");
    let reason = filled(artifact, "unavailableReason");
    if availability == "unavailable" && !reason {
        refine.at_path(
            &[json!("unavailableReason")],
            "Unavailable artifacts require a reason.",
        );
    }
    if availability == "available" && reason {
        refine.at_path(
            &[json!("unavailableReason")],
            "Available artifacts cannot have an unavailable reason.",
        );
    }
    let format = &artifact["format"];
    let readable = ["markdown", "text", "json", "jsonl", "directory_manifest"];
    if text(format, "encoding") == "utf-8" && !readable.contains(&text(format, "kind")) {
        refine.at_path(
            &[json!("format"), json!("encoding")],
            "UTF-8 encoding is valid only for readable text formats.",
        );
    }
    if text(&artifact["access"], "kind") != "agent_file"
        && artifact["recommendedTools"]
            .as_array()
            .is_some_and(|tools| !tools.is_empty())
    {
        refine.at_path(
            &[json!("recommendedTools")],
            "Only agent files may recommend inspection tools.",
        );
    }
}

/// `activeToolNameSchema`: the shape of a tool name; the registry knows which
/// exist.
pub(crate) fn tool_name(value: &mut Value, refine: &mut Refine) {
    let valid = value.as_str().is_some_and(|name| {
        Regex::new("^[a-z][a-z0-9_]{1,63}$").is_ok_and(|regex| regex.find(name).is_some())
    });
    if !valid {
        refine.refine("Invalid tool name.");
    }
}
