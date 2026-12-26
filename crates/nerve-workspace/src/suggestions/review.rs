//! The configuration review of one suggestion file: whether it runs a script,
//! what it offers and when it appears.

use std::path::Path;

use nerve_compat::text::{decode_utf8, is_whitespace};
use nerve_config::ConfigError;
use nerve_config::review::{Line, Resolved, ReviewTarget, clamp, line, source_file};
use nerve_contracts::{PromptSuggestionSourceKind as Kind, TrustedResourceKind};

use super::PromptSuggestions;
use super::document::{Source, parse_suggestion, sha256};
use super::evaluator::summarize_when;
use super::types::Definition;

/// The prompt shown whole, in UTF-16 units.
const PROMPT_MAX: usize = 120;

fn lines(definition: &Definition, project: bool) -> Vec<Line> {
    let mut lines = Vec::new();
    if definition.enable_js.is_some() {
        lines.push(line(
            "Runs a script to decide when it shows",
            true,
            Some("Runs a script"),
        ));
    }
    let prompt = definition
        .prompt
        .split(is_whitespace)
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    lines.push(line(
        format!(
            "Offers “{}”: {}",
            definition.label,
            clamp(&prompt, PROMPT_MAX)
        ),
        false,
        Some("Offers a prompt"),
    ));
    let when = summarize_when(&definition.when, false);
    let short = if when == "Always appears." {
        "Always appears"
    } else {
        "Appears on a condition"
    };
    let place = if project {
        "in this project"
    } else {
        "in every project"
    };
    let when = when.strip_suffix('.').unwrap_or(&when);
    lines.push(line(format!("{when} {place}"), false, Some(short)));
    lines
}

impl PromptSuggestions {
    pub async fn review(&self, target: &ReviewTarget) -> Result<Resolved, ConfigError> {
        let project = target.project_id.as_deref();
        let statuses = self
            .list_statuses(project)
            .await
            .map_err(|error| ConfigError::msg(error.to_string()))?;
        let scope = if project.is_some() {
            "project"
        } else {
            "user"
        };
        let status = statuses
            .iter()
            .map(|status| serde_json::to_value(status).unwrap_or_default())
            .find(|status| status["name"] == *target.id && status["sourceKind"] == scope);
        let Some(path) = status.as_ref().and_then(|status| status["path"].as_str()) else {
            let place = if project.is_some() {
                "this project"
            } else {
                "your settings"
            };
            return Err(ConfigError::msg(format!(
                "There is no prompt suggestion \"{}\" in {place} to review.",
                target.id
            )));
        };
        let bytes = tokio::fs::read(path)
            .await
            .map_err(|error| ConfigError::msg(error.to_string()))?;
        let source = Source {
            kind: if project.is_some() {
                Kind::Project
            } else {
                Kind::User
            },
            project_id: project,
        };
        let digest = sha256(&bytes);
        let raw = decode_utf8(&bytes);
        let (definition, diagnostics) =
            parse_suggestion(&source, path, &raw, Some(digest.clone()));
        let Some(definition) = definition else {
            let reasons: Vec<String> = diagnostics.iter().map(|d| d.message.clone()).collect();
            let file = Path::new(path)
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            return Err(ConfigError::msg(format!(
                "{file} has problems and cannot be reviewed until they are fixed: {}",
                reasons.join("; ")
            )));
        };
        Ok(Resolved::new(
            definition.label.clone(),
            lines(&definition, project.is_some()),
            vec![source_file(Path::new(path), None, false).await],
            digest,
            TrustedResourceKind::PromptSuggestion,
            path,
        ))
    }
}
