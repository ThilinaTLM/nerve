//! Which of the effective suggestions apply now, and what Settings says about each.

use nerve_compat::utf16;
use nerve_contracts::{
    FileDiagnostic, PromptSuggestion, PromptSuggestionStatus, PromptSuggestionTrustRequest,
    PromptSuggestionWhen, TrustState,
};
use serde_json::json;

use super::document::diagnostic;
use super::types::{Definition, Situation};
use crate::launches::logs::now_iso;

const PREVIEW_MAX: usize = 2_000;

pub(super) type Trust<'a> = &'a dyn Fn(&Definition) -> TrustState;

fn matches_when(when: &PromptSuggestionWhen, situation: &Situation) -> bool {
    let git = &situation.git;
    let repos = &git.repos;
    let github = git.github.is_some_and(|g| g.available && g.authenticated);
    let any = |test: fn(&super::types::Repo) -> bool| repos.iter().any(test);
    let checks = [
        (when.git_dirty, any(|r| r.summary.dirty)),
        (when.has_repos, !repos.is_empty()),
        (when.github_authenticated, github),
        (when.git_ahead, any(|r| r.summary.ahead.unwrap_or(0) > 0)),
        (when.git_behind, any(|r| r.summary.behind.unwrap_or(0) > 0)),
        (when.on_base_branch, any(|r| r.summary.on_base_branch)),
        (when.has_pull_request, any(|r| r.pull_request().is_some())),
    ];
    if checks
        .iter()
        .any(|(wanted, actual)| wanted.is_some_and(|wanted| wanted != *actual))
    {
        return false;
    }
    match &when.permission_rule_sets {
        None => true,
        Some(sets) => situation.conversation.as_ref().is_some_and(|c| {
            !c.permission_rule_set_id.is_empty() && sets.contains(&c.permission_rule_set_id)
        }),
    }
}

/// "Appears when…" for a declarative `when` and an optional predicate.
pub(super) fn summarize_when(when: &PromptSuggestionWhen, has_js: bool) -> String {
    let choices = [
        (
            when.has_repos,
            "the project has Git repositories",
            "there are no Git repositories",
        ),
        (
            when.git_dirty,
            "a repository has uncommitted changes",
            "no repository has uncommitted changes",
        ),
        (
            when.git_ahead,
            "a repository has commits to push",
            "no repository has commits to push",
        ),
        (
            when.git_behind,
            "a repository is behind its upstream",
            "no repository is behind its upstream",
        ),
        (
            when.on_base_branch,
            "a repository is on its base branch",
            "no repository is on its base branch",
        ),
        (
            when.has_pull_request,
            "the current branch has an open pull request",
            "the current branch has no open pull request",
        ),
        (
            when.github_authenticated,
            "GitHub CLI is authenticated",
            "GitHub CLI is not authenticated",
        ),
    ];
    let mut parts: Vec<String> = choices
        .into_iter()
        .filter_map(|(value, yes, no)| Some(if value? { yes } else { no }.to_owned()))
        .collect();
    if let Some(sets) = when.permission_rule_sets.as_ref().filter(|s| !s.is_empty()) {
        parts.push(format!(
            "the conversation uses the {} permission rule set",
            sets.join(" or ")
        ));
    }
    if has_js {
        parts.push("a custom JavaScript check passes".to_owned());
    }
    if parts.is_empty() {
        "Always appears.".to_owned()
    } else {
        format!("Appears when {}.", parts.join(", and "))
    }
}

fn preview(value: &str) -> String {
    if utf16::len(value) > PREVIEW_MAX {
        format!("{}…", utf16::truncate(value, PREVIEW_MAX))
    } else {
        value.to_owned()
    }
}

/// `overridden_by` is the source of the same-named definition that wins over this one.
pub(super) fn status(
    definition: &Definition,
    trust: Trust<'_>,
    overridden_by: Option<&Definition>,
) -> Option<PromptSuggestionStatus> {
    let summary = match definition.builtin {
        Some(builtin) => builtin.condition_summary().to_owned(),
        None => summarize_when(&definition.when, definition.enable_js.is_some()),
    };
    let shown = match definition.builtin {
        Some(builtin) => builtin.preview(),
        None => definition.prompt.clone(),
    };
    let state = if definition.requires_trust() {
        json!(trust(definition))
    } else {
        json!("not_required")
    };
    let mut value = json!({
        "definitionKey": definition.definition_key,
        "name": definition.name,
        "label": definition.label,
        "path": definition.path,
        "sourceKind": definition.kind,
        "requiresTrust": definition.requires_trust(),
        "status": state,
        "enabled": definition.enabled,
        "defaultEnabled": definition.default_enabled,
        "conditionSummary": summary,
        "promptPreview": preview(&shown),
    });
    let optional = [
        ("trustId", definition.trust_id.as_ref().map(|v| json!(v))),
        (
            "description",
            definition.description.as_ref().map(|v| json!(v)),
        ),
        (
            "projectId",
            definition.project_id.as_ref().map(|v| json!(v)),
        ),
        (
            "predicateHash",
            definition.predicate_hash.as_ref().map(|v| json!(v)),
        ),
        ("userEnabled", definition.user_enabled.map(|v| json!(v))),
        (
            "projectEnabled",
            definition.project_enabled.map(|v| json!(v)),
        ),
        (
            "overriddenBy",
            overridden_by.map(|winner| json!(winner.kind)),
        ),
    ];
    for (key, field) in optional {
        if let Some(field) = field {
            value[key] = field;
        }
    }
    serde_json::from_value(value).ok()
}

fn platform() -> &'static str {
    match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        other => other,
    }
}

#[derive(Default)]
pub(super) struct Evaluated {
    pub suggestions: Vec<PromptSuggestion>,
    pub trust_requests: Vec<PromptSuggestionTrustRequest>,
    pub diagnostics: Vec<FileDiagnostic>,
}

fn predicate_passes(
    definition: &Definition,
    code: &str,
    context: &str,
    diagnostics: &mut Vec<FileDiagnostic>,
) -> bool {
    match nerve_sandbox::predicate::evaluate(code, context, &definition.path) {
        Ok(passed) => passed,
        Err(error) => {
            let message = format!("enable predicate failed for {}: {error}", definition.name);
            diagnostics.extend(diagnostic(
                "warning",
                "enable-failed",
                message,
                &definition.path,
            ));
            false
        }
    }
}

/// Predicates run here, each for at most 50 ms: call it off the async threads.
pub(super) fn evaluate(
    situation: &Situation,
    definitions: &[Definition],
    trust: Trust<'_>,
) -> Evaluated {
    let mut context = json!({
        "timestamp": now_iso(),
        "platform": platform(),
        "project": situation.project,
        "git": situation.git,
    });
    if let Some(conversation) = &situation.conversation {
        context["conversation"] = json!(conversation);
    }
    let context = context.to_string();
    let mut result = Evaluated::default();
    for definition in definitions {
        if !definition.enabled
            || !matches_when(&definition.when, situation)
            || definition
                .builtin
                .is_some_and(|builtin| !builtin.matches(situation))
        {
            continue;
        }
        if definition.requires_trust() {
            let (Some(trust_id), Some(hash)) = (&definition.trust_id, &definition.predicate_hash)
            else {
                continue;
            };
            match trust(definition) {
                TrustState::NeedsReview => {
                    let mut request = json!({
                        "trustId": trust_id,
                        "name": definition.name,
                        "label": definition.label,
                        "path": definition.path,
                        "sourceKind": definition.kind,
                        "predicateHash": hash,
                    });
                    if let Some(description) = &definition.description {
                        request["description"] = json!(description);
                    }
                    if let Some(project) = &definition.project_id {
                        request["projectId"] = json!(project);
                    }
                    result
                        .trust_requests
                        .extend(serde_json::from_value(request).ok());
                    continue;
                }
                TrustState::Declined => continue,
                TrustState::Trusted => {}
            }
            if let Some(code) = &definition.enable_js
                && !predicate_passes(definition, code, &context, &mut result.diagnostics)
            {
                continue;
            }
        }
        let builtin = definition.builtin;
        let mut source = json!({ "kind": definition.kind, "path": definition.path });
        if let Some(project) = &definition.project_id {
            source["projectId"] = json!(project);
        }
        let mut suggestion = json!({
            "id": definition.id,
            "name": definition.name,
            "label": builtin.and_then(|b| b.label(situation)).unwrap_or_else(|| definition.label.clone()),
            "prompt": builtin.map_or_else(|| definition.prompt.clone(), |b| b.prompt(situation)),
            "order": definition.order,
            "source": source,
            "requiresTrust": definition.requires_trust(),
            "trustStatus": if definition.requires_trust() { "trusted" } else { "not_required" },
        });
        if let Some(description) = &definition.description {
            suggestion["description"] = json!(description);
        }
        if let Some(line) = builtin.and_then(|b| b.context(situation)) {
            suggestion["context"] = json!(line);
        }
        result
            .suggestions
            .extend(serde_json::from_value(suggestion).ok());
    }
    result
}
