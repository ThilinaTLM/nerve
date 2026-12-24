//! What the Status card of a pull request says: for an open one, what stands
//! between it and the merge, one line each; for a merged or closed one, what
//! happened. Every blocker [`readiness`] finds has a line here.

use nerve_client::contracts::{GithubChecksSummary, GithubPrCore, GithubPrOverview};
use nerve_ui::{IconName, Tone};

use super::checks::{Group, breakdown, summarize};
use super::detail::relative_age;
use super::merge::{Availability, availability, readiness};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Icon(IconName, Tone),
    /// The glyph of the check group that leads.
    Checks(Group),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub mark: Mark,
    pub title: String,
    pub detail: Option<String>,
}

impl Line {
    fn new(icon: IconName, tone: Tone, title: impl Into<String>) -> Self {
        Self {
            mark: Mark::Icon(icon, tone),
            title: title.into(),
            detail: None,
        }
    }

    fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into()).filter(|d: &String| !d.is_empty());
        self
    }

    /// The line about the checks, which opens the Checks tab.
    pub fn is_checks(&self) -> bool {
        matches!(self.mark, Mark::Checks(_))
    }

    /// The line names something that keeps the PR from merging.
    fn is_problem(&self) -> bool {
        match self.mark {
            Mark::Icon(_, tone) => matches!(tone, Tone::Warning | Tone::Destructive),
            Mark::Checks(group) => {
                matches!(group, Group::Failed | Group::Running | Group::Queued)
            }
        }
    }
}

/// The verdict beside the card's heading; `None` once the PR is not open.
pub fn verdict(
    core: &GithubPrCore,
    overview: Option<&GithubPrOverview>,
    checks: Option<&GithubChecksSummary>,
) -> Option<(&'static str, Tone)> {
    if core.state != "OPEN" || core.is_draft {
        return None;
    }
    let ready = readiness(core, overview?, checks?.status);
    Some(match availability(&ready) {
        Availability::Ready => ("Ready to merge", Tone::Success),
        Availability::Waiting { .. } => ("Waiting", Tone::Warning),
        Availability::Blocked { .. } => ("Blocked", Tone::Destructive),
    })
}

/// `failed`: the overview could not be loaded.
pub fn lines(
    core: &GithubPrCore,
    overview: Option<&GithubPrOverview>,
    checks: Option<&GithubChecksSummary>,
    failed: bool,
    now_ms: i64,
) -> Vec<Line> {
    let checks = checks.and_then(checks_line);
    match core.state.as_str() {
        "MERGED" => return outcome(merged(overview, now_ms), checks),
        "CLOSED" => return outcome(closed(overview, now_ms), checks),
        _ => {}
    }
    let mut lines = Vec::new();
    if core.is_draft {
        lines.push(
            Line::new(IconName::GitPullRequestDraft, Tone::Neutral, "Draft")
                .detail("Not ready for review yet"),
        );
    }
    lines.extend(checks);
    let Some(overview) = overview else {
        lines.push(if failed {
            Line::new(
                IconName::TriangleAlert,
                Tone::Neutral,
                "Merge status unavailable",
            )
        } else {
            Line::new(IconName::Clock, Tone::Neutral, "Checking merge status")
        });
        return lines;
    };
    lines.extend(review_line(overview));
    lines.push(conflicts_line(overview));
    lines.extend(freshness_line(core, overview));
    if overview.merge_settings.allowed_methods.is_empty() {
        lines.push(Line::new(
            IconName::CircleX,
            Tone::Destructive,
            "No merge method is enabled",
        ));
    }
    // GitHub gives no reason of its own; the other lines usually do.
    if overview.merge_state_status.as_deref() == Some("BLOCKED")
        && !lines.iter().any(Line::is_problem)
    {
        lines.push(
            Line::new(IconName::ShieldAlert, Tone::Warning, "Branch protection")
                .detail("Its requirements are not satisfied"),
        );
    }
    lines
}

fn outcome(line: Line, checks: Option<Line>) -> Vec<Line> {
    std::iter::once(line).chain(checks).collect()
}

fn merged(overview: Option<&GithubPrOverview>, now_ms: i64) -> Line {
    let by = overview.and_then(|o| o.merged_by.as_deref());
    let title = by.map_or("Merged".to_string(), |by| format!("Merged by {by}"));
    let age = relative_age(overview.and_then(|o| o.merged_at.as_deref()), now_ms);
    let commit = overview
        .and_then(|o| o.merge_commit_oid.as_deref())
        .map(|oid| format!("as {}", oid.get(..7).unwrap_or(oid)));
    let parts: Vec<String> = [Some(age).filter(|a| !a.is_empty()), commit]
        .into_iter()
        .flatten()
        .collect();
    Line::new(IconName::GitMerge, Tone::Info, title).detail(parts.join(" \u{b7} "))
}

fn closed(overview: Option<&GithubPrOverview>, now_ms: i64) -> Line {
    Line::new(
        IconName::GitPullRequestClosed,
        Tone::Destructive,
        "Closed without merging",
    )
    .detail(relative_age(
        overview.and_then(|o| o.closed_at.as_deref()),
        now_ms,
    ))
}

fn checks_line(checks: &GithubChecksSummary) -> Option<Line> {
    let summary = summarize(&checks.runs);
    // With one kind of result the headline has already said it.
    let mut parts = Vec::from_iter(Some(breakdown(checks)).filter(|b| b.contains(", ")));
    if summary.required_not_passing > 0 {
        parts.push(format!(
            "{} required not passing",
            summary.required_not_passing
        ));
    }
    Some(
        Line {
            mark: Mark::Checks(summary.lead()?),
            title: summary.headline,
            detail: None,
        }
        .detail(parts.join(" \u{b7} ")),
    )
}

fn review_line(overview: &GithubPrOverview) -> Option<Line> {
    Some(match overview.review_decision.as_deref()? {
        "APPROVED" => Line::new(IconName::Check, Tone::Success, "Approved"),
        "CHANGES_REQUESTED" => {
            Line::new(IconName::TriangleAlert, Tone::Warning, "Changes requested")
        }
        "REVIEW_REQUIRED" => Line::new(IconName::Eye, Tone::Warning, "Review required")
            .detail("Needs an approving review"),
        _ => return None,
    })
}

fn conflicts_line(overview: &GithubPrOverview) -> Line {
    let dirty = overview.merge_state_status.as_deref() == Some("DIRTY");
    match overview.mergeable.as_deref() {
        Some("CONFLICTING") => {}
        _ if dirty => {}
        Some("MERGEABLE") => {
            return Line::new(IconName::Check, Tone::Success, "No conflicts");
        }
        _ => {
            return Line::new(IconName::Clock, Tone::Neutral, "Checking for conflicts")
                .detail("GitHub is calculating mergeability");
        }
    }
    Line::new(IconName::X, Tone::Destructive, "Merge conflicts").detail("Resolve them to merge")
}

/// How far the branch is behind its base: a problem only when GitHub
/// requires an up-to-date branch.
fn freshness_line(core: &GithubPrCore, overview: &GithubPrOverview) -> Option<Line> {
    let base = &core.base_ref_name;
    let required = overview.merge_state_status.as_deref() == Some("BEHIND");
    let title = match overview.behind_by {
        Some(1) => format!("1 commit behind {base}"),
        Some(n) if n > 1 => format!("{n} commits behind {base}"),
        _ if required => format!("Behind {base}"),
        Some(_) => {
            return Some(Line::new(
                IconName::Check,
                Tone::Success,
                format!("Up to date with {base}"),
            ));
        }
        None => return None,
    };
    Some(if required {
        Line::new(IconName::TriangleAlert, Tone::Warning, title)
            .detail("Update the branch to merge")
    } else {
        Line::new(IconName::GitBranch, Tone::Neutral, title)
    })
}

#[cfg(test)]
#[path = "tests/status.rs"]
mod tests;
