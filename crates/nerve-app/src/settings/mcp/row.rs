//! One server as `mcp.servers.list` reports it, and what a row and its page
//! say about it (the web's `mcp-view.ts`, `mcp-item.ts` and the row's status
//! line).

use nerve_client::contracts::TrustState;
use serde::Deserialize;

use super::form::Entry;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ServerState {
    Connected,
    Idle,
    Failed,
    Disabled,
    NeedsReview,
    Declined,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    User,
    Project,
}

impl Scope {
    pub fn key(self) -> &'static str {
        match self {
            Scope::User => "user",
            Scope::Project => "project",
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct SecretStatus {
    pub name: String,
    pub set: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ServerRow {
    pub name: String,
    pub scope: Scope,
    pub inherited: bool,
    pub replaces_user: bool,
    pub shadowed: bool,
    pub description: Option<String>,
    pub entry: Entry,
    pub state: ServerState,
    pub error: Option<String>,
    pub review: TrustState,
    pub enabled: bool,
    pub tool_count: Option<u64>,
    pub secrets: Vec<SecretStatus>,
}

impl ServerRow {
    /// Waiting for the user's decision on its exact entry.
    pub fn pending(&self) -> bool {
        self.review != TrustState::Trusted
    }

    pub fn secret_status(&self) -> Vec<(String, bool)> {
        self.secrets
            .iter()
            .map(|s| (s.name.clone(), s.set))
            .collect()
    }

    /// The command line or URL, as one line.
    pub fn command_line(&self) -> String {
        let text = |key: &str| self.entry.get(key).and_then(|v| v.as_str());
        if let Some(url) = text("url") {
            return url.to_string();
        }
        let args = self.entry.get("args").and_then(|v| v.as_array());
        text("command")
            .into_iter()
            .chain(args.into_iter().flatten().filter_map(|v| v.as_str()))
            .collect::<Vec<_>>()
            .join(" ")
            .trim()
            .to_string()
    }

    /// The status line when it is not working. A declined server is the
    /// user's choice and shows a badge instead.
    pub fn problem(&self) -> Option<String> {
        match self.state {
            ServerState::Failed => Some(
                self.error
                    .clone()
                    .unwrap_or_else(|| "Could not connect.".into()),
            ),
            ServerState::NeedsReview => Some("Needs review".into()),
            _ => None,
        }
    }

    /// Where it comes from, the tool count, and the description or command.
    pub fn summary(&self) -> String {
        let origin = if self.shadowed {
            Some("Replaced in project")
        } else if self.replaces_user {
            Some("Replaces yours")
        } else if self.inherited {
            Some("From your settings")
        } else {
            None
        };
        let tools = self
            .tool_count
            .map(|count| format!("{count} {}", if count == 1 { "tool" } else { "tools" }));
        let what = self
            .description
            .clone()
            .unwrap_or_else(|| self.command_line());
        origin
            .map(str::to_string)
            .into_iter()
            .chain(tools)
            .chain(Some(what))
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    }

    pub fn item_id(&self) -> String {
        item_id(self.scope, &self.name)
    }
}

/// The settings item of one server: its scope and name, since a project server
/// and one of the user's can share a name.
pub fn item_id(scope: Scope, name: &str) -> String {
    format!("{}:{name}", scope.key())
}

pub fn parse_item_id(id: &str) -> Option<(Scope, &str)> {
    let (scope, name) = id.split_once(':')?;
    let scope = match scope {
        "user" => Scope::User,
        "project" => Scope::Project,
        _ => return None,
    };
    (!name.is_empty()).then_some((scope, name))
}

#[cfg(test)]
#[path = "tests/row.rs"]
mod tests;
