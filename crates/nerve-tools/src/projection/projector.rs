//! Choosing the candidate and the view of one result.

use nerve_contracts::{
    AgentProjectionSnapshot, AgentProjectionSnapshotRecovery, AgentResultProfileId,
    AgentResultStrategyId, ToolArtifactRole,
};
use serde_json::Value;

use super::candidates::sanitize_url;
use super::measure::{measure_blocks, measure_text};
use super::strategies::{self, End, Projection};
use super::values::{content_blocks, fallback_text, first_string, get, js_string, recovers};
use super::{Block, Candidate, Context, DenialSource, Policy, ProjectedResult, Status, profiles};

/// Projects a result with its tool's policy; without one, as bounded text.
pub fn project(context: &Context, policy: Option<Policy>) -> ProjectedResult {
    let terminal = has_terminal_outcome(context);
    let (profile, strategy, candidate) = if terminal {
        (
            AgentResultProfileId::TerminalOutcome,
            AgentResultStrategyId::TerminalOutcome,
            terminal_candidate(context, policy),
        )
    } else {
        let profile = match policy {
            Some(policy) => policy.profile.unwrap_or_else(|| web_profile(context)),
            None => AgentResultProfileId::ConservativeFallback,
        };
        let strategy = policy.map_or(AgentResultStrategyId::Head, |p| p.overflow);
        let candidate = policy
            .and_then(|p| p.builder.build(context))
            .unwrap_or_else(|| fallback(context));
        (profile, strategy, candidate)
    };

    project_candidate(candidate, profile, strategy, terminal)
}

/// Fits a built candidate into the budgets of its profile.
pub(super) fn project_candidate(
    candidate: Candidate,
    profile: AgentResultProfileId,
    strategy: AgentResultStrategyId,
    terminal: bool,
) -> ProjectedResult {
    let original = measure_blocks(&candidate.blocks);
    let fitting = strategies::unchanged_if_fits(&candidate, profile);
    let fast_path = fitting.is_some();
    let (projection, used) = match fitting {
        Some(projection) => (projection, AgentResultStrategyId::Unchanged),
        None => (apply(strategy, &candidate, profile), strategy),
    };
    let displayed = measure_blocks(&projection.blocks);
    let recovery = match candidate.artifacts.iter().find(|a| recovers(a)) {
        _ if fast_path => AgentProjectionSnapshotRecovery::None,
        Some(a) if a.id == "complete_payload" => AgentProjectionSnapshotRecovery::CompletePayload,
        Some(_) => AgentProjectionSnapshotRecovery::Artifact,
        None => AgentProjectionSnapshotRecovery::None,
    };
    let mut roles: Vec<ToolArtifactRole> = Vec::new();
    for artifact in &candidate.artifacts {
        if !roles.contains(&artifact.role) {
            roles.push(artifact.role);
        }
    }
    let continuation = candidate.continuation;
    ProjectedResult {
        blocks: projection.blocks,
        snapshot: AgentProjectionSnapshot {
            version: Default::default(),
            profile,
            strategy: used,
            terminal_outcome_precedence: terminal,
            fast_path,
            recovery,
            artifact_roles: roles,
            counts: projection.counts,
            original_text_bytes: original.bytes as u64,
            displayed_text_bytes: displayed.bytes as u64,
            original_text_lines: original.lines as u64,
            displayed_text_lines: displayed.lines as u64,
            continuation: (!continuation.is_empty()).then_some(continuation),
        },
    }
}

/// Whether text is shown whole in the model view of `profile`.
pub fn fits_inline(profile: AgentResultProfileId, text: &str) -> bool {
    let measured = measure_text(text);
    let budget = profiles::inline(profile);
    measured.bytes <= budget.max_bytes && measured.lines <= budget.max_lines
}

fn interrupted(context: &Context) -> bool {
    context.phase.as_deref() == Some("interrupted")
        || context
            .error_details
            .as_ref()
            .is_some_and(|d| get(d, "code") == "interrupted")
}

fn has_terminal_outcome(context: &Context) -> bool {
    context.status != Status::Completed || interrupted(context)
}

/// A fetched file is described; anything else is prose.
fn web_profile(context: &Context) -> AgentResultProfileId {
    let saved = context
        .validated_artifacts
        .iter()
        .any(|a| a.role == ToolArtifactRole::PrimaryResult && super::values::available(a));
    if saved {
        AgentResultProfileId::PrimaryFileResult
    } else {
        AgentResultProfileId::NetworkProse
    }
}

fn apply(
    strategy: AgentResultStrategyId,
    candidate: &Candidate,
    profile: AgentResultProfileId,
) -> Projection {
    use AgentResultStrategyId as S;
    let overflow = profiles::overflow(profile);
    match strategy {
        S::Tail => strategies::bounded(candidate, overflow, End::Tail, None),
        S::HeadTail => strategies::head_tail(candidate, profile),
        S::ItemAware => strategies::item_aware(candidate, profile),
        S::ContinuationAware => strategies::continuation_aware(candidate, profile),
        S::ArtifactIndex => strategies::artifact_index(candidate, profile),
        S::TerminalOutcome => strategies::bounded(
            candidate,
            profiles::overflow(AgentResultProfileId::TerminalOutcome),
            End::Tail,
            None,
        ),
        S::Head | S::Unchanged => strategies::bounded(candidate, overflow, End::Head, None),
    }
}

fn fallback(context: &Context) -> Candidate {
    let blocks = content_blocks(&context.result)
        .unwrap_or_else(|| vec![Block::text(fallback_text(&context.result))]);
    Candidate {
        blocks,
        artifacts: context.validated_artifacts.clone(),
        ..Candidate::default()
    }
}

/// What the call was about, for the message of a failure.
fn terminal_resource(context: &Context) -> Option<String> {
    let result = &context.result;
    let details = get(result, "details");
    let args = &context.args;
    let pair = |key| [get(result, key), get(details, key)];
    let [issue, issue_details] = pair("issueKey");
    let [page, page_details] = pair("pageId");
    let [review, review_details] = pair("reviewId");
    first_string(&[
        get(result, "path"),
        get(details, "path"),
        get(details, "url"),
        get(args, "path"),
        get(args, "taskId"),
        get(result, "taskId"),
        get(details, "taskId"),
        issue,
        issue_details,
        page,
        page_details,
        review,
        review_details,
    ])
    .map(sanitize_url)
}

/// Plain wording for the common filesystem errno messages.
fn plain_reason(reason: &str, resource: Option<&str>) -> String {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    // libuv has no name for EDQUOT, so Node reports a full disk quota by number.
    const QUOTA: &str = "Unknown system error -122";
    if reason
        .match_indices(QUOTA)
        .any(|(at, _)| !reason[at + QUOTA.len()..].starts_with(word))
    {
        return "disk quota exceeded; cannot write".to_owned();
    }
    let code = reason.split(|c| !word(c)).find_map(|token| match token {
        "ENOENT" => Some("path not found"),
        "EACCES" => Some("permission denied"),
        "EISDIR" => Some("is a directory"),
        "ENOTDIR" => Some("not a directory"),
        _ => None,
    });
    let Some(wording) = code else {
        return reason.to_owned();
    };
    let quoted = reason.split('\'').collect::<Vec<_>>();
    // The first non-empty text between two quotes.
    let path = (1..quoted.len().saturating_sub(1))
        .map(|i| quoted[i])
        .find(|text| !text.is_empty())
        .or(resource);
    match path {
        Some(path) => format!("{wording}: {path}"),
        None => wording.to_owned(),
    }
}

/// Drops a leading tool name the reason repeats.
fn without_tool_prefix<'a>(reason: &'a str, tool: &str) -> &'a str {
    let Some(rest) = reason
        .get(..tool.len())
        .filter(|head| head.eq_ignore_ascii_case(tool))
        .map(|_| &reason[tool.len()..])
    else {
        return reason;
    };
    let trimmed = match rest.strip_prefix(':') {
        Some(after) => nerve_compat::text::trim_start(after),
        None => {
            let after = nerve_compat::text::trim_start(rest);
            if after.len() == rest.len() {
                return reason;
            }
            after
        }
    };
    if trimmed.is_empty() { reason } else { trimmed }
}

fn terminal_candidate(context: &Context, policy: Option<Policy>) -> Candidate {
    let resource = policy.and_then(|_| terminal_resource(context));
    let raw = context
        .error_details
        .as_ref()
        .and_then(|d| Some(get(d, "message")).filter(|m| !m.is_null()))
        .map(js_string)
        .or_else(|| context.error.clone())
        .unwrap_or_default();
    let reason = plain_reason(nerve_compat::text::trim(&raw), resource.as_deref());
    let reason = without_tool_prefix(&reason, &context.tool_name);
    let interrupted = interrupted(context);
    let detail = if reason.is_empty() {
        String::new()
    } else {
        format!(" {reason}")
    };
    let text = if context.status == Status::Denied {
        match context.denial_source {
            Some(DenialSource::User) => "denied by user, not run.".to_owned(),
            Some(DenialSource::Policy) => format!("denied by policy, not run.{detail}"),
            None => format!("denied, not run.{detail}"),
        }
    } else if interrupted || context.status == Status::Cancelled {
        let how = if interrupted {
            "interrupted"
        } else {
            "cancelled"
        };
        format!("{how}, no rollback implied.{detail}")
    } else {
        let mut text = if reason.is_empty() {
            "failed.".to_owned()
        } else {
            reason.to_owned()
        };
        // Show the resource only when the reason does not already name it.
        if let Some(resource) = &resource
            && !text.contains(resource.as_str())
            && !context
                .args
                .as_object()
                .is_some_and(|args| args.values().any(|v| v == &Value::from(resource.as_str())))
        {
            text.push_str(&format!(" ({resource})"));
        }
        text
    };
    Candidate {
        blocks: vec![Block::text(format!("{}: {text}", context.tool_name))],
        artifacts: {
            let mut all = context.validated_artifacts.clone();
            all.extend(context.complete_payload.clone());
            all
        },
        ..Candidate::default()
    }
}
