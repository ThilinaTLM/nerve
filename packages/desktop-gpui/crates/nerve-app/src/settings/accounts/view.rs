//! What the Accounts page derives (the web's `accounts-view` and
//! `account-health`): the rows, the search, the level moves and the health of
//! a connection.

use chrono::{DateTime, Utc};
use serde::Deserialize;

use std::collections::HashMap;

use crate::settings::extensions::model::{Account, AccountKind, Accounts};

/// The extension that defines a kind.
#[derive(Clone, Debug, PartialEq)]
pub struct Owner {
    pub id: String,
    pub name: String,
    /// The open project's own extension: its accounts stay in that project.
    pub project_only: bool,
}

#[derive(Clone, Debug)]
pub struct Row {
    pub account: Account,
    /// Absent when no registered extension defines the account's kind.
    pub kind: Option<AccountKind>,
    pub owner: Option<Owner>,
}

/// The page's rows: every user-level account and those of the open project.
/// Accounts of other projects belong to those projects' own settings.
pub fn visible_rows(
    data: &Accounts,
    project: Option<&str>,
    owners: &HashMap<String, Owner>,
) -> Vec<Row> {
    data.accounts
        .iter()
        .filter(|a| a.level == "user" || project.is_some() && a.project_id.as_deref() == project)
        .map(|account| Row {
            account: account.clone(),
            kind: data.kinds.iter().find(|k| k.kind == account.kind).cloned(),
            owner: owners.get(&account.kind).cloned(),
        })
        .collect()
}

pub fn level_label(level: &str) -> &'static str {
    if level == "project" {
        "Project"
    } else {
        "User"
    }
}

pub fn state_label(state: &str) -> &'static str {
    match state {
        "ready" => "Ready",
        "needs_sign_in" => "Needs sign-in",
        "failed" => "Failed",
        _ => "Unavailable",
    }
}

/// The first filled field of an account in its kind's order.
pub fn summary(row: &Row) -> Option<String> {
    row.kind.as_ref()?.fields.keys().find_map(|key| {
        let value = row.account.fields.get(key)?.as_str()?;
        (key != "name" && !value.is_empty()).then(|| value.to_string())
    })
}

fn search_text(row: &Row, project: Option<&str>) -> String {
    let account = &row.account;
    let kind = row.kind.as_ref();
    [
        Some(account.name.as_str()),
        Some(kind.map_or(account.kind.as_str(), |k| &k.label)),
        Some(&account.kind),
        kind.and_then(|k| k.platform.as_deref()),
        row.owner.as_ref().map(|o| o.name.as_str()),
        Some(level_label(&account.level)),
        project.filter(|_| account.level == "project"),
        Some(state_label(&account.state)),
        summary(row).as_deref(),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ")
    .to_lowercase()
}

/// Rows matching every word of the query; a blank query matches all.
pub fn search<'a>(rows: &'a [Row], query: &str, project: Option<&str>) -> Vec<&'a Row> {
    let query = query.to_lowercase();
    rows.iter()
        .filter(|row| {
            let text = search_text(row, project);
            query.split_whitespace().all(|word| text.contains(word))
        })
        .collect()
}

#[derive(Debug, PartialEq)]
pub struct LevelChoices {
    /// Where Move goes; absent when the account cannot move.
    pub move_to: Option<&'static str>,
    pub duplicate: Vec<&'static str>,
}

/// The moves and copies an account offers; the server has the last word.
pub fn level_choices(row: &Row, has_project: bool) -> LevelChoices {
    let to_user = !row.owner.as_ref().is_some_and(|o| o.project_only);
    let move_to = if row.account.level == "user" {
        has_project.then_some("project")
    } else {
        to_user.then_some("user")
    };
    let duplicate = [to_user.then_some("user"), has_project.then_some("project")]
        .into_iter()
        .flatten()
        .collect();
    LevelChoices { move_to, duplicate }
}

/// What to tell before duplicating an account signed in through its provider.
pub fn duplicate_warning(row: &Row, signs_in: bool) -> Option<String> {
    (signs_in && row.account.state == "ready").then(|| {
        format!(
            "“{}” is signed in. The copy shares its sign-in; when the service rotates the \
             refresh token, whichever copy refreshes first signs the other out, and that one \
             needs to sign in again.",
            row.account.name
        )
    })
}

/// The account's status line when it is not ready.
pub fn problem(account: &Account) -> Option<String> {
    let fallback = match account.state.as_str() {
        "needs_sign_in" => "Needs credentials",
        "failed" => "The credential does not work",
        "unavailable" => "Its extension is off or gone",
        _ => return None,
    };
    Some(
        account
            .error
            .clone()
            .unwrap_or_else(|| fallback.to_string()),
    )
}

/// The latest connection test of an account (`AccountHealth`).
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Health {
    pub kind: String,
    pub account_id: String,
    pub status: String,
    pub message: Option<String>,
    pub checked_at: String,
}

/// The label of a test result. "Credentials rejected" is only for a refused
/// secret.
pub fn health_label(status: Option<&str>) -> &'static str {
    match status {
        Some("verified") => "Verified",
        Some("rejected") => "Credentials rejected",
        Some("restricted") => "Access restricted",
        Some("unavailable") => "Not available",
        Some("unreachable") => "Couldn’t check",
        _ => "Not checked",
    }
}

/// A result the row names as its problem.
pub fn unhealthy(status: Option<&str>) -> bool {
    matches!(status, Some("rejected" | "restricted" | "unreachable"))
}

/// "checked just now", "checked 5 min ago", …; empty for an unreadable time.
pub fn checked_ago(checked_at: &str, now: DateTime<Utc>) -> Option<String> {
    let at = DateTime::parse_from_rfc3339(checked_at).ok()?;
    let minutes = (now - at.with_timezone(&Utc)).num_minutes().max(0);
    Some(match minutes {
        0 => "checked just now".to_string(),
        1..60 => format!("checked {minutes} min ago"),
        60..1440 => format!("checked {} h ago", minutes / 60),
        _ => format!("checked {} d ago", minutes / 1440),
    })
}

/// One line naming the status, the reason and when it was checked.
pub fn health_summary(health: &Health, now: DateTime<Utc>) -> String {
    let status = health.status.as_str();
    let reason = health
        .message
        .as_deref()
        .and_then(|m| m.lines().next())
        .map(str::trim)
        .filter(|reason| !reason.is_empty() && status != "verified")
        .map(|reason| match reason.char_indices().nth(90) {
            Some(_) => format!("{}…", reason.chars().take(89).collect::<String>()),
            None => reason.to_string(),
        });
    [
        Some(health_label(Some(status)).to_string()),
        reason,
        checked_ago(&health.checked_at, now),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}

#[cfg(test)]
#[path = "tests/view.rs"]
mod tests;
