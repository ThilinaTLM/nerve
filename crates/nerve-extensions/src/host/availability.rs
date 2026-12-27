//! Which namespaces and tools a conversation can use. Port of
//! `tools/src/extension-host/availability.ts`.

use super::definition::{Extension, Requires};
use super::http::settings_page;
use super::ports::{CredentialState, HostPorts};
use super::session::ExtensionSession;
use crate::quick::{Availability, RunEnv};
use nerve_contracts::AccountKind;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Whether an extension is on, and its effective settings.
pub struct ExtensionState {
    pub enabled: bool,
    pub settings: Map<String, Value>,
}

pub struct Derived {
    pub namespaces: BTreeMap<String, Availability>,
    pub tools: BTreeMap<String, Availability>,
}

struct Gate<'a> {
    enabled_by: &'a [String],
    requires: &'a Requires,
    /// The `availability` hook's target, when the definition has one.
    hook: Option<Value>,
}

fn label_of(extension: &Extension, key: &str) -> String {
    let field = extension.settings.fields.get(key);
    let field = field.and_then(|f| serde_json::to_value(f).ok());
    field
        .and_then(|f| f["label"].as_str().map(str::to_owned))
        .unwrap_or_else(|| key.to_owned())
}

fn unconfigured(reason: String, fix: String) -> Availability {
    Availability {
        configured: false,
        available: false,
        reason,
        fix,
    }
}

fn unavailable(reason: String, fix: String) -> Availability {
    Availability {
        configured: true,
        available: false,
        reason,
        fix,
    }
}

/// The secrets an account kind holds, by their labels.
fn secret_labels(kind: &AccountKind) -> Vec<String> {
    let kind = serde_json::to_value(kind).unwrap_or_default();
    let label = |secret: &Value| secret["label"].as_str().unwrap_or_default().to_owned();
    match kind["secrets"].as_object() {
        Some(secrets) => secrets.values().map(label).collect(),
        None => kind.get("secret").map(label).into_iter().collect(),
    }
}

async fn account_state(
    extension: &Arc<Extension>,
    state: &ExtensionState,
    field: &str,
    ports: &HostPorts,
    env: &Arc<RunEnv>,
    session: &Arc<ExtensionSession>,
    check_secrets: bool,
) -> Option<Availability> {
    let context = session.context(extension, env);
    let kinds: Vec<AccountKind> = context
        .kinds_of_field(field)
        .into_iter()
        .filter_map(|id| context.account_kind(&id).map(|(kind, _)| kind))
        .collect();
    let id = state.settings.get(field).and_then(Value::as_str);
    let mut kind = kinds.first();
    let mut account = None;
    if let Some(id) = id.filter(|id| !id.is_empty()) {
        for candidate in &kinds {
            let selection = super::ports::AccountSelection {
                extension_id: &extension.id,
                field,
            };
            account = ports.accounts.get(&candidate.kind, id, selection).await;
            if account.is_some() {
                kind = Some(candidate);
                break;
            }
        }
    }
    let labels: Vec<&str> = kinds.iter().map(|k| k.label.as_str()).collect();
    let label = match labels.join(" or ") {
        label if label.is_empty() => "account".to_owned(),
        label => label,
    };
    let place = settings_page(&extension.name);
    let (Some(kind), Some(account)) = (kind, account) else {
        return Some(unavailable(
            format!("no {label} is selected, or the selected one no longer exists."),
            format!(
                "Ask the user to choose the {label} to use, and to sign in to it if needed, in {place}."
            ),
        ));
    };
    if !check_secrets {
        return None;
    }
    let id = account["id"].as_str().unwrap_or_default();
    let name = &kind.label;
    Some(match ports.accounts.state(&kind.kind, id).await {
        CredentialState::Ready => return None,
        CredentialState::NeedsSignIn => {
            let why = ports.accounts.problem(&kind.kind, id).await;
            let why = why.map_or_else(String::new, |why| {
                format!(" ({})", why.strip_suffix('.').unwrap_or(&why))
            });
            unavailable(
                format!("the selected {name} needs sign-in{why}."),
                format!(
                    "Ask the user to sign in to the account, or add its {}, in {place}.",
                    secret_labels(kind).join(" and ")
                ),
            )
        }
        CredentialState::Failed => unavailable(
            format!("the selected {name} is signed in but its credential does not work."),
            format!("Ask the user to check the account in {place}."),
        ),
        CredentialState::Unavailable => unavailable(
            format!("the extension that defines the selected {name} is off or gone."),
            format!("Ask the user to enable that extension or choose another account in {place}."),
        ),
    })
}

async fn state_of(
    extension: &Arc<Extension>,
    state: &ExtensionState,
    gate: Gate<'_>,
    ports: &HostPorts,
    env: &Arc<RunEnv>,
    session: &Arc<ExtensionSession>,
    check_secrets: bool,
) -> Availability {
    let place = settings_page(&extension.name);
    let name = &extension.name;
    if !state.enabled {
        return unconfigured(
            format!("the {name} extension is switched off."),
            format!("Ask the user to enable it in {place}."),
        );
    }
    let on = |key: &String| state.settings.get(key) == Some(&Value::Bool(true));
    if !gate.enabled_by.is_empty() && !gate.enabled_by.iter().any(on) {
        let labels: Vec<String> = gate
            .enabled_by
            .iter()
            .map(|key| label_of(extension, key))
            .collect();
        let labels = labels.join(" and ");
        let several = gate.enabled_by.len() > 1;
        return unconfigured(
            format!(
                "{labels} {} switched off in the {name} extension.",
                if several { "are" } else { "is" }
            ),
            format!(
                "Ask the user to enable {} in {place}.",
                if several { "one" } else { &labels }
            ),
        );
    }
    if let Some(field) = &gate.requires.account {
        let found =
            account_state(extension, state, field, ports, env, session, check_secrets).await;
        if let Some(found) = found {
            return found;
        }
    }
    if let Some(target) = gate.hook {
        let context = session.context(extension, env);
        let given = [("availabilityTarget".to_owned(), target)];
        let code = session.code(extension);
        let verdict = code
            .invoke(
                "availability",
                given.into_iter().collect(),
                Some(&context),
                None,
            )
            .await;
        // A hook that fails leaves the gate open: the call reports the failure.
        if let Ok(verdict) = verdict
            && verdict["available"] == false
        {
            let text = |key: &str| verdict[key].as_str().unwrap_or_default().to_owned();
            return unavailable(text("reason"), text("fix"));
        }
    }
    Availability {
        configured: true,
        available: true,
        reason: String::new(),
        fix: String::new(),
    }
}

/// The state of every namespace and tool of `extensions`. `env` serves the hooks; `session`
/// is disposed by the caller.
pub async fn derive(
    extensions: &[Arc<Extension>],
    state: impl Fn(&str) -> Option<ExtensionState>,
    ports: &HostPorts,
    env: &Arc<RunEnv>,
    session: &Arc<ExtensionSession>,
    check_secrets: bool,
) -> Derived {
    let mut derived = Derived {
        namespaces: BTreeMap::new(),
        tools: BTreeMap::new(),
    };
    for extension in extensions {
        let Some(state) = state(&extension.id) else {
            continue;
        };
        for namespace in &extension.namespaces {
            let gate = Gate {
                enabled_by: &namespace.enabled_by,
                requires: &namespace.requires,
                hook: namespace
                    .availability
                    .then(|| json!({ "kind": "namespace", "id": namespace.id })),
            };
            let found = state_of(extension, &state, gate, ports, env, session, check_secrets).await;
            derived.namespaces.insert(namespace.id.clone(), found);
        }
        for tool in &extension.tools {
            let gate = Gate {
                enabled_by: &tool.enabled_by,
                requires: &tool.requires,
                hook: tool
                    .availability
                    .then(|| json!({ "kind": "tool", "name": tool.name })),
            };
            let found = state_of(extension, &state, gate, ports, env, session, check_secrets).await;
            derived.tools.insert(tool.name.clone(), found);
        }
    }
    derived
}
