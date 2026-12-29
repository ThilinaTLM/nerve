//! Which item a review target is, where Settings shows it (the web's
//! `review-target-page.ts`) and what a blocked call waits for
//! (`blocked-review.ts`).

use nerve_client::contracts::{
    ConfigurationReviewTarget as Target, ConfigurationReviewTargetKind as Kind,
    ConfigurationReviewTargetScope as Scope,
};
use nerve_ui::prelude::IconName;
use serde_json::Value;

use crate::settings_target::SettingsTarget;

/// Two items with the same kind, scope, project and id are the same item.
pub fn same(a: &Target, b: &Target) -> bool {
    a.kind == b.kind
        && a.scope == b.scope
        && a.id == b.id
        && (a.scope == Scope::User || a.project_id == b.project_id)
}

/// Where an item is listed and decided in Settings (the review dialog's
/// settings button). `profile_page` says which of the two profile pages lists a
/// profile; `None` means Agents.
pub fn settings_page(
    target: &Target,
    profile_page: impl Fn(&Target) -> Option<&'static str>,
) -> Option<SettingsTarget> {
    let id = &target.id;
    let scope = match target.scope {
        Scope::User => "user",
        Scope::Project => "project",
    };
    let scoped = || Some(format!("{scope}:{id}"));
    let (page, item) = match target.kind {
        Kind::AgentProfile => (profile_page(target).unwrap_or("agents"), scoped()),
        Kind::Skill => ("skills", scoped()),
        Kind::Extension => ("extensions", Some(id.clone())),
        // The enablement file is decided on the list; a suggestion on its page.
        Kind::PromptSuggestion => (
            "suggestions",
            (!id.ends_with(".json")).then(|| match target.scope {
                Scope::Project => format!(
                    "project:{}:{id}",
                    target.project_id.as_deref().unwrap_or("")
                ),
                Scope::User => format!("user:{id}"),
            }),
        ),
        Kind::PromptTemplate => ("prompt-templates", None),
        Kind::McpServers => ("mcp-servers", (id != "mcp.json").then(scoped).flatten()),
        Kind::RuleSet => ("permission-rules", Some(id.clone())),
        Kind::PermissionOverlay => ("permission-rules", None),
        Kind::AgentPreferences => ("general", None),
        Kind::LaunchCatalog => return None,
    };
    Some(SettingsTarget {
        project_id: (target.scope == Scope::Project)
            .then(|| target.project_id.clone())
            .flatten(),
        item,
        ..SettingsTarget::page(page)
    })
}

/// The identity icon of each reviewable kind, as on the settings pages.
pub fn icon(kind: Kind) -> IconName {
    match kind {
        Kind::AgentPreferences => IconName::SlidersHorizontal,
        Kind::AgentProfile => IconName::Users,
        Kind::RuleSet | Kind::PermissionOverlay => IconName::Shield,
        Kind::LaunchCatalog => IconName::Rocket,
        Kind::McpServers => IconName::Plug,
        Kind::Skill => IconName::Library,
        Kind::PromptSuggestion => IconName::Lightbulb,
        Kind::PromptTemplate => IconName::SquareSlash,
        Kind::Extension => IconName::Blocks,
    }
}

/// The items a configuration-blocked call waits for: a pending rule set or
/// permissions file. `request` is the interaction's request; project files
/// need the call's project.
pub fn blocked_targets(request: &Value, project_id: Option<&str>) -> Vec<Target> {
    let Some(diagnostics) = request.get("diagnostics").and_then(Value::as_array) else {
        return Vec::new();
    };
    let target = |d: &Value| {
        let field = |k: &str| d.get(k).and_then(Value::as_str).unwrap_or_default();
        if field("code") != "needs-review" {
            return None;
        }
        let scope = match field("scope") {
            "conversation" => return None,
            "user" => Scope::User,
            _ => Scope::Project,
        };
        let path = Some(field("path"))
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| field("document"));
        let mut parts = path.rsplit(['/', '\\']);
        let name = parts.next().unwrap_or(path);
        let (kind, id) = if parts.next() == Some("rule-sets") {
            (Kind::RuleSet, name.strip_suffix(".json").unwrap_or(name))
        } else {
            (Kind::PermissionOverlay, name)
        };
        let project_id = match scope {
            Scope::User => None,
            Scope::Project => Some(project_id?.to_string()),
        };
        Some(Target {
            id: id.to_string(),
            kind,
            project_id,
            scope,
        })
    };
    diagnostics.iter().filter_map(target).collect()
}

#[cfg(test)]
#[path = "tests/target.rs"]
mod tests;
