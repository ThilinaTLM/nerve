//! What an extension adds to a tool's row (the web's
//! `tool-extension-links.ts` and the parts of `extensions-view.ts` and
//! `platforms.ts` it needs): its summary, or a problem and where to fix it.

use indexmap::IndexMap;
use serde::Deserialize;
use serde_json::Value;

/// Names Quick script always has (`RUNTIME_NAMESPACES`).
const RUNTIME_NAMESPACES: [&str; 3] = ["files", "artifacts", "image"];

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Extension {
    pub metadata: Metadata,
    pub settings_schema: Schema,
    pub account_kinds: Vec<AccountKind>,
    pub uses: Vec<PlatformUse>,
    pub enabled: Resolved,
    pub fields: IndexMap<String, Resolved>,
    pub availability: IndexMap<String, Availability>,
    pub tool_availability: IndexMap<String, Availability>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Metadata {
    pub id: String,
    pub name: String,
    pub contributes: Contributes,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Contributes {
    pub namespaces: Vec<Namespace>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Namespace {
    pub id: String,
    pub helper: bool,
    pub requires_account: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Schema {
    pub fields: IndexMap<String, Field>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Field {
    #[serde(rename = "type")]
    pub kind_of: String,
    /// An account field's kind or kinds.
    pub kind: Value,
    pub platform: Option<String>,
    pub section: Option<Value>,
    pub advanced: bool,
    pub visible_when: Option<Value>,
}

impl Field {
    fn account_kinds(&self) -> Vec<&str> {
        match &self.kind {
            Value::String(kind) => vec![kind],
            Value::Array(kinds) => kinds.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Resolved {
    pub value: Value,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Availability {
    pub available: bool,
    pub configured: bool,
    pub reason: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct AccountKind {
    pub kind: String,
    pub platform: Option<String>,
    pub origins: Vec<String>,
    /// An `oauth2` provider is an object.
    pub provider: Value,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct PlatformUse {
    pub platform: String,
    pub scopes: Vec<String>,
    pub origins: Option<Vec<String>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Account {
    pub kind: String,
    pub id: String,
    pub name: String,
    pub level: String,
    pub project_id: Option<String>,
}

/// `accounts.list`: the accounts seen from the tab's project, and the kinds.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Accounts {
    pub accounts: Vec<Account>,
    pub kinds: Vec<AccountKind>,
}

impl Accounts {
    pub fn visible(mut self, project: Option<&str>) -> Self {
        self.accounts.retain(|a| {
            a.level == "user" || (project.is_some() && a.project_id.as_deref() == project)
        });
        self
    }

    fn of_platform<'a>(&'a self, platform: &'a str) -> impl Iterator<Item = &'a Account> {
        self.accounts.iter().filter(move |account| {
            self.kinds
                .iter()
                .any(|k| k.kind == account.kind && k.platform.as_deref() == Some(platform))
        })
    }

    /// The accounts an `account` field offers. `eligible` narrows a platform
    /// field to the definitions the extension may select.
    fn choices<'a>(&'a self, field: &'a Field, eligible: Option<&[&str]>) -> Vec<&'a Account> {
        match &field.platform {
            Some(platform) => self
                .of_platform(platform)
                .filter(|a| eligible.is_none_or(|kinds| kinds.contains(&a.kind.as_str())))
                .collect(),
            None => field
                .account_kinds()
                .into_iter()
                .flat_map(|kind| self.accounts.iter().filter(move |a| a.kind == kind))
                .collect(),
        }
    }
}

/// The host part of an origin pattern, matched without a regular expression:
/// `*` is one label, `{field}` anything.
#[derive(Debug)]
enum HostToken {
    Literal(String),
    Label,
    Any,
}

fn split_origin(origin: &str) -> Option<(&str, &str)> {
    let rest = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"))?;
    let scheme = &origin[..origin.len() - rest.len() - 3];
    Some((scheme, rest.split('/').next().filter(|h| !h.is_empty())?))
}

fn host_tokens(host: &str) -> Vec<HostToken> {
    let mut tokens = Vec::new();
    let mut literal = String::new();
    let mut chars = host.chars();
    while let Some(c) = chars.next() {
        let token = match c {
            '*' => HostToken::Label,
            '{' => {
                chars.by_ref().find(|c| *c == '}');
                HostToken::Any
            }
            c => {
                literal.push(c.to_ascii_lowercase());
                continue;
            }
        };
        if !literal.is_empty() {
            tokens.push(HostToken::Literal(std::mem::take(&mut literal)));
        }
        tokens.push(token);
    }
    if !literal.is_empty() {
        tokens.push(HostToken::Literal(literal));
    }
    tokens
}

fn match_host(tokens: &[HostToken], host: &str) -> bool {
    let Some((token, rest)) = tokens.split_first() else {
        return host.is_empty();
    };
    if let HostToken::Literal(literal) = token {
        return host
            .strip_prefix(literal.as_str())
            .is_some_and(|host| match_host(rest, host));
    }
    let label = matches!(token, HostToken::Label);
    for (start, c) in host.char_indices() {
        if label && c == '.' {
            break;
        }
        if match_host(rest, &host[start + c.len_utf8()..]) {
            return true;
        }
    }
    false
}

fn origin_covers(definition: &str, origin: &str) -> bool {
    if definition == "*" {
        return true;
    }
    let (Some((scheme, host)), Some((wide_scheme, wide))) =
        (split_origin(origin), split_origin(definition))
    else {
        return false;
    };
    scheme == wide_scheme
        && (host.eq_ignore_ascii_case(wide)
            || match_host(&host_tokens(wide), &host.to_ascii_lowercase()))
}

/// The account kinds the extension's account settings may select
/// (`eligibleKindLabels`): its own and those of the platforms it uses.
fn eligible_kinds<'a>(extension: &'a Extension, kinds: &'a [AccountKind]) -> Vec<&'a str> {
    let used = extension.uses.iter().flat_map(|uses| {
        kinds.iter().filter(move |kind| {
            kind.platform.as_deref() == Some(uses.platform.as_str())
                && uses.origins.as_ref().is_none_or(|origins| {
                    origins
                        .iter()
                        .all(|o| kind.origins.iter().any(|c| origin_covers(c, o)))
                })
                && (uses.scopes.is_empty() || kind.provider.is_object())
        })
    });
    used.chain(&extension.account_kinds)
        .map(|kind| kind.kind.as_str())
        .collect()
}

fn sentence(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

#[derive(Debug, PartialEq, Eq)]
pub struct Fix {
    pub extension: String,
    pub label: String,
    /// The section of the extension's page.
    pub section: &'static str,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ToolExtensionState {
    pub summary: Option<String>,
    pub problem: Option<String>,
    pub fix: Option<Fix>,
    /// The switch cannot be used until the problem is fixed.
    pub disabled: bool,
}

/// The fields of one account kind that the page merges into the accounts
/// section.
fn merged_account_field(extension: &Extension, key: &str) -> bool {
    let kinds_of = |field: &Field| -> Option<String> {
        match field.account_kinds()[..] {
            [kind] if field.kind_of == "account" => Some(kind.to_string()),
            _ => None,
        }
    };
    let Some(field) = extension.settings_schema.fields.get(key) else {
        return false;
    };
    let Some(kind) = kinds_of(field) else {
        return false;
    };
    extension.account_kinds.iter().any(|k| k.kind == kind)
        && field.section.is_none()
        && !field.advanced
        && field.visible_when.is_none()
        && extension
            .settings_schema
            .fields
            .values()
            .filter(|other| kinds_of(other).as_deref() == Some(kind.as_str()))
            .count()
            == 1
}

/// The switched-on namespaces that cannot be used, in the manifest's order.
fn unavailable(extension: &Extension) -> impl Iterator<Item = (&str, &Availability)> {
    extension
        .availability
        .iter()
        .filter(|(_, state)| state.configured && !state.available)
        .map(|(id, state)| (id.as_str(), state))
}

fn namespace<'a>(extension: &'a Extension, id: &str) -> Option<&'a Namespace> {
    extension
        .metadata
        .contributes
        .namespaces
        .iter()
        .find(|n| n.id == id)
}

fn is_helper(extension: &Extension, id: &str) -> bool {
    namespace(extension, id).is_some_and(|n| n.helper)
}

/// What the user does about an extension's problem.
fn extension_fix(extension: &Extension, accounts: &Accounts) -> (String, &'static str) {
    let key = unavailable(extension)
        .next()
        .and_then(|(id, _)| namespace(extension, id)?.requires_account.as_deref());
    let field = key.and_then(|key| extension.settings_schema.fields.get(key));
    let (Some(key), Some(field)) = (key, field.filter(|f| f.kind_of == "account")) else {
        return ("Review".into(), "settings");
    };
    let eligible = eligible_kinds(extension, &accounts.kinds);
    if accounts.choices(field, Some(&eligible)).is_empty() {
        ("Add account".into(), "accounts")
    } else if merged_account_field(extension, key) {
        ("Choose account".into(), "accounts")
    } else {
        ("Choose account".into(), "settings")
    }
}

/// The Quick script row: the namespaces that are on, or the first one that
/// cannot be used. Other core rows follow no extension.
pub fn core_tool_state(
    id: &str,
    extensions: &[Extension],
    accounts: &Accounts,
) -> Option<ToolExtensionState> {
    if id != "quick_script" {
        return None;
    }
    let on = || extensions.iter().filter(|e| e.enabled.value == true);
    for extension in on() {
        if let Some((_, state)) = unavailable(extension).find(|(id, _)| !is_helper(extension, id)) {
            let (label, section) = extension_fix(extension, accounts);
            return Some(ToolExtensionState {
                problem: Some(sentence(&state.reason)),
                fix: Some(Fix {
                    extension: extension.metadata.id.clone(),
                    label,
                    section,
                }),
                ..Default::default()
            });
        }
    }
    let mut names: Vec<&str> = RUNTIME_NAMESPACES.to_vec();
    for extension in on() {
        names.extend(
            extension
                .availability
                .iter()
                .filter(|(id, state)| state.configured && !is_helper(extension, id))
                .map(|(id, _)| id.as_str()),
        );
    }
    Some(ToolExtensionState {
        summary: Some(names.join(", ")),
        ..Default::default()
    })
}

/// What the contributing extension says about one of its direct tools.
pub fn extension_tool_state(
    tool: &str,
    owner: &Extension,
    accounts: &Accounts,
) -> ToolExtensionState {
    let name = &owner.metadata.name;
    let id = owner.metadata.id.clone();
    if owner.enabled.value != true {
        return ToolExtensionState {
            disabled: true,
            problem: Some(format!("Turned off in the {name} extension")),
            fix: Some(Fix {
                extension: id,
                label: format!("Open {name}"),
                section: "settings",
            }),
            summary: None,
        };
    }
    if let Some(state) = owner.tool_availability.get(tool)
        && !state.available
    {
        let eligible = eligible_kinds(owner, &accounts.kinds);
        let takes_accounts = !eligible.is_empty() || !owner.uses.is_empty();
        let has_accounts = accounts
            .accounts
            .iter()
            .any(|a| eligible.contains(&a.kind.as_str()));
        let label = match (takes_accounts, has_accounts) {
            (false, _) => "Review",
            (true, true) => "Choose account",
            (true, false) => "Add account",
        };
        return ToolExtensionState {
            problem: Some(sentence(&state.reason)),
            fix: Some(Fix {
                extension: id,
                label: label.into(),
                section: if takes_accounts && !has_accounts {
                    "accounts"
                } else {
                    "settings"
                },
            }),
            ..Default::default()
        };
    }
    let selected = owner
        .settings_schema
        .fields
        .iter()
        .filter(|(_, field)| field.kind_of == "account")
        .filter_map(|(key, field)| {
            let value = owner.fields.get(key)?.value.as_str()?;
            let account = accounts
                .choices(field, None)
                .into_iter()
                .find(|a| a.id == value)?;
            Some(account.name.clone())
        });
    let parts: Vec<String> = std::iter::once(format!("{name} extension"))
        .chain(selected)
        .collect();
    ToolExtensionState {
        summary: Some(parts.join(" · ")),
        ..Default::default()
    }
}

#[cfg(test)]
#[path = "tests/links.rs"]
mod tests;
