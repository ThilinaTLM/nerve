//! What the Extensions page shows, derived from the daemon's view (the web's
//! `extensions-view.ts`, the account summaries of `accounts-view.ts` and the
//! platform rules of `contracts/…/platforms.ts`).

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::model::{Account, AccountKind, CatalogEntry, Extension, Field, FieldType, PlatformUse};

/// The level the page edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Level {
    User,
    Project,
}

impl Level {
    pub fn key(self) -> &'static str {
        match self {
            Level::User => "user",
            Level::Project => "project",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountChoice {
    pub id: String,
    pub name: String,
    pub detail: Option<String>,
    pub kind: String,
}

/// Accounts by kind, and by `platform:<name>`.
pub type AccountChoices = BTreeMap<String, Vec<AccountChoice>>;

fn platform_key(platform: &str) -> String {
    format!("platform:{platform}")
}

/// The accounts a level sees: the user's, and the project's own.
pub fn visible_accounts<'a>(accounts: &'a [Account], project: Option<&str>) -> Vec<&'a Account> {
    accounts
        .iter()
        .filter(|account| {
            account.level != "project"
                || (project.is_some() && account.project_id.as_deref() == project)
        })
        .collect()
}

/// The values of the kind's text fields, joined for one quiet line.
pub fn account_summary(account: &Account, kind: Option<&AccountKind>) -> Option<String> {
    let values: Vec<String> = kind?
        .own_fields()
        .into_iter()
        .filter(|(_, field)| !matches!(field.kind, FieldType::Boolean | FieldType::Number))
        .filter_map(|(key, field)| {
            let value = account.fields.get(&key)?.as_str()?;
            if value.is_empty() {
                return None;
            }
            if let Some(option) = field.options.iter().find(|o| o.value == value) {
                return Some(option.label.clone());
            }
            let plain = value
                .strip_prefix("https://")
                .or_else(|| value.strip_prefix("http://"))
                .unwrap_or(value);
            Some(plain.strip_suffix('/').unwrap_or(plain).to_string())
        })
        .collect();
    (!values.is_empty()).then(|| values.join(", "))
}

pub fn account_choices(accounts: &[&Account], kinds: &[AccountKind]) -> AccountChoices {
    let mut choices = AccountChoices::new();
    for account in accounts {
        let kind = kinds.iter().find(|k| k.kind == account.kind);
        let label = kind.map_or(account.kind.as_str(), |k| k.label.as_str());
        let base = |detail: Option<String>| AccountChoice {
            id: account.id.clone(),
            name: account.name.clone(),
            detail,
            kind: account.kind.clone(),
        };
        choices
            .entry(account.kind.clone())
            .or_default()
            .push(base(account_summary(account, kind)));
        if let Some(platform) = kind.and_then(|k| k.platform.as_deref()) {
            let detail = [Some(label.to_string()), account_summary(account, kind)]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ");
            choices
                .entry(platform_key(platform))
                .or_default()
                .push(base(Some(detail)));
        }
    }
    choices
}

// ── Platforms ────────────────────────────────────────────────────────────

enum Token<'a> {
    Literal(&'a str),
    /// `*`: one host label.
    Label,
    /// `{field}`: any host text.
    Any,
}

/// The `scheme://host` of an origin pattern, as scheme and host.
fn split_origin(pattern: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = pattern.split_once("://")?;
    if !matches!(scheme, "http" | "https") {
        return None;
    }
    let host = rest.split('/').next().unwrap_or_default();
    (!host.is_empty()).then_some((scheme, host))
}

fn host_tokens(host: &str) -> Vec<Token<'_>> {
    fn literals<'a>(text: &'a str, tokens: &mut Vec<Token<'a>>) {
        for (index, piece) in text.split('*').enumerate() {
            if index > 0 {
                tokens.push(Token::Label);
            }
            if !piece.is_empty() {
                tokens.push(Token::Literal(piece));
            }
        }
    }
    let mut tokens = Vec::new();
    let mut rest = host;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let template = after.find('}').filter(|close| {
            let name = &after[..*close];
            name.starts_with(|c: char| c.is_ascii_alphabetic())
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.')
        });
        let Some(close) = template else {
            break;
        };
        literals(&rest[..open], &mut tokens);
        tokens.push(Token::Any);
        rest = &after[close + 1..];
    }
    literals(rest, &mut tokens);
    tokens
}

fn match_host(tokens: &[Token], host: &str) -> bool {
    let Some((token, rest)) = tokens.split_first() else {
        return host.is_empty();
    };
    if let Token::Literal(literal) = token {
        return host
            .get(..literal.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(literal))
            && match_host(rest, &host[literal.len()..]);
    }
    for (index, c) in host.char_indices() {
        if matches!(token, Token::Label) && c == '.' {
            break;
        }
        if match_host(rest, &host[index + c.len_utf8()..]) {
            return true;
        }
    }
    false
}

/// Whether the origin pattern `origin` lies within `definition`.
fn origin_covers(definition: &str, origin: &str) -> bool {
    if definition == "*" {
        return true;
    }
    if origin == "*" {
        return false;
    }
    let (Some((wide_scheme, wide)), Some((scheme, own))) =
        (split_origin(definition), split_origin(origin))
    else {
        return false;
    };
    if wide_scheme.eq_ignore_ascii_case(scheme) && wide.eq_ignore_ascii_case(own) {
        return true;
    }
    // Only a bare origin can match a pattern.
    origin == format!("{scheme}://{own}")
        && wide_scheme == scheme.to_ascii_lowercase()
        && match_host(&host_tokens(wide), &own.to_ascii_lowercase())
}

/// Whether accounts of `kind` may serve an extension's use of a platform.
fn serves(kind: &AccountKind, platform_use: &PlatformUse) -> bool {
    kind.platform.as_deref() == Some(platform_use.platform.as_str())
        && platform_use.origins.as_ref().is_none_or(|origins| {
            origins.iter().all(|origin| {
                kind.origins
                    .iter()
                    .any(|definition| origin_covers(definition, origin))
            })
        })
        && (platform_use.scopes.is_empty() || kind.provider.is_object())
}

/// The kinds an extension's account settings may select, with their labels.
pub fn eligible_kinds(extension: &Extension, kinds: &[AccountKind]) -> BTreeMap<String, String> {
    extension
        .uses
        .iter()
        .flat_map(|platform_use| kinds.iter().filter(|kind| serves(kind, platform_use)))
        .chain(&extension.account_kinds)
        .map(|kind| (kind.kind.clone(), kind.label.clone()))
        .collect()
}

/// The accounts an account field offers.
pub fn account_choices_for(
    field: &Field,
    accounts: &AccountChoices,
    kind_labels: Option<&BTreeMap<String, String>>,
) -> Vec<AccountChoice> {
    if let Some(platform) = &field.platform {
        return accounts
            .get(&platform_key(platform))
            .into_iter()
            .flatten()
            .filter(|account| kind_labels.is_none_or(|labels| labels.contains_key(&account.kind)))
            .cloned()
            .collect();
    }
    let kinds = field.account_kinds();
    kinds
        .iter()
        .flat_map(|kind| {
            accounts.get(*kind).into_iter().flatten().map(|account| {
                let mut account = account.clone();
                if kinds.len() > 1 {
                    let label = kind_labels
                        .and_then(|labels| labels.get(*kind))
                        .cloned()
                        .unwrap_or_else(|| (*kind).to_string());
                    account.detail = Some(match account.detail {
                        Some(detail) => format!("{label} · {detail}"),
                        None => label,
                    });
                }
                account
            })
        })
        .collect()
}

// ── Fields ───────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub struct FieldItem {
    pub key: String,
    pub field: Field,
    pub value: Option<Value>,
    /// Shown read-only with this reason.
    pub read_only: Option<String>,
    /// This level's entry sets the field.
    pub set: bool,
}

impl FieldItem {
    pub fn editable(&self) -> bool {
        self.read_only.is_none()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldSection {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub fields: Vec<FieldItem>,
    pub advanced: Vec<FieldItem>,
}

impl FieldSection {
    fn items(&self) -> impl Iterator<Item = &FieldItem> {
        self.fields.iter().chain(&self.advanced)
    }

    fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.advanced.is_empty()
    }
}

fn read_only_reason(
    extension: &Extension,
    key: &str,
    field: &Field,
    level: Level,
) -> Option<String> {
    let source = extension
        .resolved(key)
        .map(|r| r.source)
        .unwrap_or_default();
    if source.locked {
        let by = source.profile.as_deref().unwrap_or("the active profile");
        return Some(format!("Locked by {by}"));
    }
    if extension.read_only {
        return Some("Written by a newer version of Nerve; edit the file or update".to_string());
    }
    if !field.allows(level.key()) {
        return Some(
            match level {
                Level::Project => "Set in your user settings",
                Level::User => "Not settable in user settings",
            }
            .to_string(),
        );
    }
    None
}

/// One section per schema section, "Settings" first for the rest; hidden
/// fields left out, advanced ones apart.
pub fn field_sections(extension: &Extension, level: Level) -> Vec<FieldSection> {
    let section = |id: &str, title: &str, description: Option<String>| FieldSection {
        id: id.to_string(),
        title: title.to_string(),
        description,
        fields: Vec::new(),
        advanced: Vec::new(),
    };
    let mut sections = vec![section("settings", "Settings", None)];
    for declared in &extension.settings_schema.sections {
        sections.push(section(
            &declared.id,
            &declared.title,
            declared.description.clone(),
        ));
    }
    for (key, field) in extension.schema_fields() {
        let Some(resolved) = extension.resolved(&key).filter(|r| r.visible) else {
            continue;
        };
        let index = sections
            .iter()
            .position(|s| field.section.as_ref() == Some(&s.id))
            .unwrap_or(0);
        let item = FieldItem {
            read_only: read_only_reason(extension, &key, &field, level),
            set: extension.stored_setting(&key).is_some(),
            value: Some(resolved.value).filter(|v| !v.is_null()),
            key,
            field,
        };
        if item.field.advanced {
            sections[index].advanced.push(item);
        } else {
            sections[index].fields.push(item);
        }
    }
    sections.retain(|s| !s.is_empty());
    sections
}

fn host_of(text: &str) -> String {
    url::Url::parse(text)
        .ok()
        .and_then(|url| {
            let host = url.host_str()?.to_string();
            Some(match url.port() {
                Some(port) => format!("{host}:{port}"),
                None => host,
            })
        })
        .unwrap_or_else(|| text.to_string())
}

fn number_text(value: &Value) -> String {
    match value.as_f64() {
        Some(n) if n.fract() == 0. && n.abs() < 1e15 => format!("{}", n as i64),
        _ => value
            .as_str()
            .map_or_else(|| value.to_string(), str::to_string),
    }
}

/// A value as one short phrase; none when unset.
pub fn display_value(
    field: &Field,
    value: Option<&Value>,
    accounts: &AccountChoices,
    model_label: &dyn Fn(&Value) -> Option<String>,
) -> Option<String> {
    let value = value.filter(|v| !v.is_null() && v.as_str() != Some(""))?;
    let text = || number_text(value);
    Some(match field.kind {
        FieldType::Boolean => if value == &Value::Bool(true) {
            "On"
        } else {
            "Off"
        }
        .to_string(),
        FieldType::String if field.format.as_deref() == Some("url") => host_of(&text()),
        FieldType::String => text(),
        FieldType::Number => match &field.unit {
            Some(unit) => format!("{} {unit}", text()),
            None => text(),
        },
        FieldType::Enum => field
            .options
            .iter()
            .find(|o| Some(o.value.as_str()) == value.as_str())
            .map_or_else(text, |o| o.label.clone()),
        FieldType::Account => {
            account_choices_for(field, accounts, None)
                .into_iter()
                .find(|a| Some(a.id.as_str()) == value.as_str())?
                .name
        }
        FieldType::Model | FieldType::ImageModel => {
            let name = model_label(value).or_else(|| {
                let model = value["modelId"].as_str()?;
                Some(format!(
                    "{}/{model}",
                    value["provider"].as_str().unwrap_or_default()
                ))
            })?;
            match value["reasoningLevel"].as_str() {
                Some(level) => format!("{name} · {level}"),
                None => name,
            }
        }
        FieldType::AgentProfile | FieldType::PermissionRuleSet => text(),
    })
}

pub fn sentence(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// The row's status line: the selected account, the switches that are on,
/// then other visible values; else the description.
pub fn extension_summary(extension: &Extension, accounts: &AccountChoices) -> String {
    let (mut account, mut on, mut others) = (Vec::new(), Vec::new(), Vec::new());
    for (key, field) in extension.schema_fields() {
        let visible = extension.resolved(&key).is_some_and(|r| r.visible);
        if !visible || field.advanced {
            continue;
        }
        let value = extension.value(&key);
        if field.kind == FieldType::Boolean {
            if value == Some(&Value::Bool(true)) {
                on.push(field.label.clone());
            }
            continue;
        }
        let Some(text) = display_value(&field, value, accounts, &|_| None) else {
            continue;
        };
        if field.kind == FieldType::Account {
            account.push(text);
        } else {
            others.push(text);
        }
    }
    let mut parts = account;
    if !on.is_empty() {
        parts.push(on.join(", "));
    }
    parts.extend(others);
    if parts.is_empty() {
        extension.metadata.description.clone()
    } else {
        parts.join(" · ")
    }
}

// ── Problems ─────────────────────────────────────────────────────────────

/// The first namespace that is switched on but cannot be used.
fn unavailable(extension: &Extension) -> Option<(String, String)> {
    extension
        .namespaces_available()
        .into_iter()
        .find(|(_, state)| state.configured && !state.available)
        .map(|(id, state)| (id, state.reason))
}

/// The agent's reason, when the extension is on but cannot be fully used.
pub fn extension_problem(extension: &Extension) -> Option<String> {
    if !extension.enabled.value {
        return None;
    }
    unavailable(extension).map(|(_, reason)| sentence(&reason))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    pub label: &'static str,
    /// The detail section that holds it.
    pub section: &'static str,
}

/// What the user does about [`extension_problem`].
pub fn extension_fix(
    extension: &Extension,
    accounts: &AccountChoices,
    kinds: &[AccountKind],
) -> Option<Fix> {
    extension_problem(extension)?;
    let (failing, _) = unavailable(extension)?;
    let required = extension
        .metadata
        .contributes
        .namespaces
        .iter()
        .find(|n| n.id == failing)
        .and_then(|n| n.requires_account.as_deref());
    let account = required
        .and_then(|key| Some((key, extension.field(key)?)))
        .filter(|(_, field)| field.kind == FieldType::Account);
    let Some((key, field)) = account else {
        return Some(Fix {
            label: "Review",
            section: "settings",
        });
    };
    let eligible = eligible_kinds(extension, kinds);
    Some(
        if account_choices_for(&field, accounts, Some(&eligible)).is_empty() {
            Fix {
                label: "Add account",
                section: "accounts",
            }
        } else {
            Fix {
                label: "Choose account",
                section: if merged_account_fields(extension).iter().any(|k| k == key) {
                    "accounts"
                } else {
                    "settings"
                },
            }
        },
    )
}

// ── Detail layout ────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub enum FeatureControl {
    /// The namespace's own switch, moved here from Settings.
    Switch(Box<FieldItem>),
    /// Loads with the extension.
    Follows,
    /// A tool or skill: the row opens its page.
    Opens(&'static str),
    /// Its switch stays in Settings.
    Setting { on: bool, section: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeatureKind {
    Namespace,
    Tool,
    Skill,
}

impl FeatureKind {
    pub fn label(self) -> &'static str {
        match self {
            FeatureKind::Namespace => "Quick script",
            FeatureKind::Tool => "Tool",
            FeatureKind::Skill => "Skill",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FeatureRow {
    pub kind: FeatureKind,
    pub id: String,
    pub title: String,
    pub summary: Option<String>,
    pub control: FeatureControl,
    pub problem: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// Account fields shown as their kind's account list, with the kind.
    pub accounts: Vec<(FieldItem, String)>,
    pub sections: Vec<FieldSection>,
    pub features: Vec<FeatureRow>,
    pub helpers: Vec<String>,
}

/// Account fields that merge with their kind's list: the only field of a kind
/// the extension defines, not placed on purpose.
pub fn merged_account_fields(extension: &Extension) -> Vec<String> {
    let fields: Vec<(String, Field)> = extension
        .schema_fields()
        .into_iter()
        .filter(|(_, field)| field.kind == FieldType::Account)
        .collect();
    let single = |field: &Field| match field.account_kinds().as_slice() {
        [kind] => Some(kind.to_string()),
        _ => None,
    };
    fields
        .iter()
        .filter(|(_, field)| {
            single(field).is_some_and(|kind| {
                extension.account_kinds.iter().any(|k| k.kind == kind)
                    && field.section.is_none()
                    && !field.advanced
                    && field.visible_when.is_none()
                    && fields
                        .iter()
                        .filter(|(_, other)| single(other).as_ref() == Some(&kind))
                        .count()
                        == 1
            })
        })
        .map(|(key, _)| key.clone())
        .collect()
}

fn feature_problem(state: Option<super::model::Availability>) -> Option<String> {
    state
        .filter(|s| s.configured && !s.available)
        .map(|s| sentence(&s.reason))
}

pub fn detail_layout(extension: &Extension, level: Level) -> Layout {
    let namespaces = &extension.metadata.contributes.namespaces;
    let listed: Vec<_> = namespaces.iter().filter(|n| !n.helper).collect();
    let sections = field_sections(extension, level);
    let placed: Vec<(&str, &FieldItem)> = sections
        .iter()
        .flat_map(|s| s.items().map(|item| (s.id.as_str(), item)))
        .collect();
    let find = |key: &str| placed.iter().find(|(_, item)| item.key == key);

    let moves: Vec<&str> = placed
        .iter()
        .filter(|(_, item)| {
            let field = &item.field;
            if field.kind != FieldType::Boolean
                || field.section.is_some()
                || field.advanced
                || field.visible_when.is_some()
            {
                return false;
            }
            let mentions: Vec<_> = listed
                .iter()
                .filter(|n| n.enabled_by_keys().contains(&item.key.as_str()))
                .collect();
            mentions.len() == 1 && mentions[0].enabled_by.as_str() == Some(item.key.as_str())
        })
        .map(|(_, item)| item.key.as_str())
        .collect();

    let merged = merged_account_fields(extension);
    let accounts = placed
        .iter()
        .filter(|(_, item)| merged.contains(&item.key))
        .filter_map(|(_, item)| {
            let kind = item.field.account_kinds().first()?.to_string();
            Some(((*item).clone(), kind))
        })
        .collect();

    let mut features: Vec<FeatureRow> = listed
        .iter()
        .map(|namespace| {
            let keys = namespace.enabled_by_keys();
            let moved = namespace
                .enabled_by
                .as_str()
                .filter(|key| moves.contains(key))
                .and_then(find);
            let control = if let Some((_, item)) = moved {
                FeatureControl::Switch(Box::new((*item).clone()))
            } else if let Some((section, _)) = keys.iter().find_map(|key| find(key)) {
                FeatureControl::Setting {
                    on: keys
                        .iter()
                        .any(|key| extension.value(key) == Some(&Value::Bool(true))),
                    section: section.to_string(),
                }
            } else {
                FeatureControl::Follows
            };
            FeatureRow {
                kind: FeatureKind::Namespace,
                id: namespace.id.clone(),
                title: namespace
                    .label
                    .clone()
                    .unwrap_or_else(|| namespace.id.clone()),
                summary: namespace.summary.clone(),
                control,
                problem: feature_problem(extension.availability(&namespace.id)),
            }
        })
        .collect();
    let contributes = &extension.metadata.contributes;
    features.extend(contributes.tools.iter().map(|tool| FeatureRow {
        kind: FeatureKind::Tool,
        id: tool.name.clone(),
        title: tool.label.clone(),
        summary: Some(tool.description.clone()),
        control: FeatureControl::Opens("tools"),
        problem: feature_problem(extension.tool_availability(&tool.name)),
    }));
    features.extend(contributes.skills.iter().map(|skill| FeatureRow {
        kind: FeatureKind::Skill,
        id: skill.clone(),
        title: skill.clone(),
        summary: None,
        control: FeatureControl::Opens("skills"),
        problem: None,
    }));

    let mut hidden: Vec<String> = moves.iter().map(|key| key.to_string()).collect();
    hidden.extend(merged);
    let mut sections = sections.clone();
    for section in &mut sections {
        section.fields.retain(|item| !hidden.contains(&item.key));
    }
    sections.retain(|s| !s.is_empty());
    Layout {
        accounts,
        sections,
        features,
        helpers: namespaces
            .iter()
            .filter(|n| n.helper)
            .map(|n| n.id.clone())
            .collect(),
    }
}

/// Who fixed a field, from its read-only reason.
pub fn lock_owner(item: &FieldItem) -> Option<&str> {
    item.read_only.as_deref()?.strip_prefix("Locked by ")
}

pub fn helper_note(helpers: &[String]) -> Option<String> {
    let noun = if helpers.len() == 1 {
        "namespace"
    } else {
        "namespaces"
    };
    (!helpers.is_empty()).then(|| format!("Also loads helper {noun}: {}", helpers.join(", ")))
}

/// What this level's entry changes against where the value would otherwise
/// come from, by settings key: the text of that other value.
pub fn extension_changes(
    extension: &Extension,
    level: Level,
    accounts: &AccountChoices,
    inherited: Option<&Extension>,
) -> BTreeMap<String, String> {
    let mut changes = BTreeMap::new();
    let Some(stored) = &extension.stored else {
        return changes;
    };
    if level == Level::Project && inherited.is_none() {
        return changes;
    }
    for (key, field) in extension.schema_fields() {
        let Some(value) = stored.settings.get(&key) else {
            continue;
        };
        let base = match level {
            Level::Project => inherited.and_then(|e| e.value(&key)),
            Level::User => field.default.as_ref(),
        };
        if base == Some(value) {
            continue;
        }
        let from = display_value(&field, base, accounts, &|_| None)
            .unwrap_or_else(|| "Not set".to_string());
        changes.insert(key, from);
    }
    changes
}

/// The stored entry with `key` set to `value`, or removed when there is none.
pub fn entry_with_setting(extension: &Extension, key: &str, value: Option<Value>) -> Value {
    let mut settings = extension
        .stored
        .as_ref()
        .map(|s| s.settings.clone())
        .unwrap_or_default();
    match value {
        Some(value) => {
            settings.insert(key.to_string(), value);
        }
        None => {
            settings.shift_remove(key);
        }
    }
    let mut entry = Map::new();
    if let Some(enabled) = extension.stored.as_ref().and_then(|s| s.enabled) {
        entry.insert("enabled".to_string(), Value::Bool(enabled));
    }
    entry.insert("settings".to_string(), Value::Object(settings));
    Value::Object(entry)
}

/// The stored entry with the switch set.
pub fn entry_with_enabled(extension: &Extension, enabled: bool) -> Value {
    let settings = extension
        .stored
        .as_ref()
        .map(|s| s.settings.clone())
        .unwrap_or_default();
    serde_json::json!({ "enabled": enabled, "settings": settings })
}

/// A number input's text: blank clears, garbage is refused.
pub fn parse_number(text: &str) -> Result<Option<Value>, ()> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    if let Ok(integer) = text.parse::<i64>() {
        return Ok(Some(integer.into()));
    }
    text.parse::<f64>()
        .ok()
        .and_then(serde_json::Number::from_f64)
        .map(|n| Some(Value::Number(n)))
        .ok_or(())
}

// ── Installed extensions ─────────────────────────────────────────────────

/// The badge of a state that needs attention; `true`: destructive.
pub fn state_badge(state: &str) -> Option<(&'static str, Option<bool>)> {
    match state {
        "pending_consent" => Some(("Needs review", Some(false))),
        "incompatible" => Some(("Incompatible", Some(false))),
        "invalid" => Some(("Invalid", Some(true))),
        "shadowed" => Some(("Shadowed", None)),
        _ => None,
    }
}

pub fn installed_summary(entry: &CatalogEntry) -> String {
    let version = entry.version.as_ref().map(|v| format!("v{v}"));
    [version, entry.path.clone()]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

pub fn installed_problem(entry: &CatalogEntry) -> Option<String> {
    if entry.state == "pending_consent" {
        let update = entry.consent.as_ref().is_some_and(|c| c.update);
        return Some(
            if update {
                "Changed outside Nerve. Review what is new."
            } else {
                "Waiting for your review"
            }
            .to_string(),
        );
    }
    entry
        .diagnostics
        .iter()
        .find(|d| d.level == "error")
        .or_else(|| {
            matches!(entry.state.as_str(), "shadowed" | "incompatible")
                .then(|| entry.diagnostics.first())
                .flatten()
        })
        .map(|d| d.message.clone())
}

/// Label, value and whether the value is a path.
pub fn source_rows(entry: &CatalogEntry) -> Vec<(&'static str, String, bool)> {
    let installed = match entry.source.as_str() {
        "user" => "User",
        "builtin" => "Built-in",
        _ => "Project",
    };
    let mut rows = vec![("Installed for", installed.to_string(), false)];
    if let Some(path) = &entry.path {
        rows.push(("Folder", path.clone(), true));
    }
    if let Some(version) = &entry.version {
        rows.push(("Version", version.clone(), false));
    }
    if let Some(sdk) = &entry.sdk_version {
        rows.push(("SDK version", sdk.clone(), false));
    }
    rows
}

pub struct ConsentState {
    pub label: &'static str,
    pub description: &'static str,
    pub can_revoke: bool,
    pub can_review: bool,
}

pub fn consent_state(entry: &CatalogEntry) -> ConsentState {
    let state = |label, description, can_revoke, can_review| ConsentState {
        label,
        description,
        can_revoke,
        can_review,
    };
    match entry.state.as_str() {
        "enabled" => state(
            "Trusted",
            "You trusted this version. Revoking stops it until you trust it again.",
            true,
            false,
        ),
        "pending_consent" if entry.trust_state.as_deref() == Some("declined") => state(
            "Declined",
            "Nothing runs until you review and trust it.",
            false,
            entry.consent.is_some(),
        ),
        "pending_consent" => state(
            "Needs review",
            "Nothing runs until you trust it.",
            false,
            entry.consent.is_some(),
        ),
        _ => state(
            "Not running",
            "The extension is not loaded; see the diagnostics below.",
            false,
            false,
        ),
    }
}

#[cfg(test)]
#[path = "tests/view.rs"]
mod tests;
