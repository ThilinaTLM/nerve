//! What a user allows when consenting to an installed extension. Port of
//! `consent-summary.ts`; it reads the validated manifest.

use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

const LISTS: [&str; 7] = [
    "network",
    "models",
    "frame",
    "accounts",
    "tools",
    "ui",
    "credentials",
];

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn array(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn object(value: &Value) -> impl Iterator<Item = (&String, &Value)> {
    value.as_object().into_iter().flatten()
}

fn ui_grants(manifest: &Value) -> Vec<String> {
    let ui = &manifest["ui"];
    let mut grants = Vec::new();
    for preview in array(&ui["previews"]) {
        let id = text(&preview["id"]);
        for extension in array(&preview["match"]["extensions"]) {
            grants.push(format!("previews:{id}:{}", text(extension)));
        }
        if preview["edit"] == "custom" {
            grants.push(format!("previews-edit:{id}"));
        }
    }
    for kind in ["pages", "panels", "themes"] {
        grants.extend(array(&ui[kind]).map(|p| format!("{kind}:{}", text(&p["id"]))));
    }
    grants
}

fn origin_of(endpoint: &str) -> String {
    let start = ["http://", "https://"]
        .into_iter()
        .find(|s| endpoint.starts_with(s))
        .map(str::len);
    match start {
        Some(start) => {
            let end = endpoint[start..]
                .find(['/', '?', '#'])
                .map_or(endpoint.len(), |at| start + at);
            endpoint[..end].to_owned()
        }
        None => endpoint.to_owned(),
    }
}

fn credential_grants(manifest: &Value) -> Vec<String> {
    let mut grants = Vec::new();
    for (kind, data) in object(&manifest["accounts"]) {
        let provider = &data["provider"];
        if provider == "extension" {
            grants.push(format!("{kind}|provider|code"));
            grants.push(format!("{kind}|identity"));
            if let Some(sha) = manifest["credentials"]["sha256"].as_str() {
                grants.push(format!("{kind}|code|{sha}"));
            }
            grants.extend(
                array(&data["signInOrigins"]).map(|o| format!("{kind}|signin|{}", text(o))),
            );
        } else if provider.is_object() {
            grants.push(format!("{kind}|provider|oauth2"));
            for endpoint in [
                &provider["tokenUrl"],
                &provider["deviceAuthorizationUrl"],
                &provider["discovery"],
                &provider["revocationUrl"],
                &provider["userinfo"]["url"],
            ] {
                if let Some(endpoint) = endpoint.as_str().filter(|e| !e.is_empty()) {
                    grants.push(format!("{kind}|signin|{}", origin_of(endpoint)));
                }
            }
            grants.extend(array(&provider["scopes"]).map(|s| format!("{kind}|scope|{}", text(s))));
            if provider["userinfo"].is_object() {
                grants.push(format!("{kind}|identity"));
            }
        }
    }
    grants
}

fn sorted(values: impl IntoIterator<Item = String>) -> Value {
    let unique: BTreeSet<String> = values.into_iter().collect();
    let mut list: Vec<String> = unique.into_iter().collect();
    list.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    json!(list)
}

/// The `ExtensionGrantSnapshot` of a manifest.
pub fn grant_snapshot(manifest: &Value) -> Value {
    let mut accounts: Vec<String> = object(&manifest["accounts"])
        .map(|(kind, _)| kind.clone())
        .collect();
    let mut network: Vec<String> = array(&manifest["permissions"]["network"])
        .map(text)
        .collect();
    for (_, account) in object(&manifest["accounts"]) {
        network.extend(array(&account["origins"]).map(text));
    }
    let mut namespaces = BTreeMap::new();
    for namespace in array(&manifest["namespaces"]) {
        let methods = object(&namespace["methods"]).map(|(path, _)| path.clone());
        namespaces.insert(text(&namespace["id"]), sorted(methods));
        accounts.extend(namespace["requires"]["account"].as_str().map(str::to_owned));
    }
    for tool in array(&manifest["tools"]) {
        accounts.extend(tool["requires"]["account"].as_str().map(str::to_owned));
    }
    for use_ in array(&manifest["uses"]) {
        let platform = text(&use_["platform"]);
        accounts.push(format!("uses:{platform}"));
        accounts.extend(array(&use_["scopes"]).map(|s| format!("uses:{platform}:{}", text(s))));
    }
    json!({
        "network": sorted(network),
        "models": sorted(array(&manifest["permissions"]["models"]).map(text)),
        "frame": sorted(array(&manifest["permissions"]["frame"]).map(text)),
        "accounts": sorted(accounts),
        "namespaces": namespaces.into_iter().collect::<Map<String, Value>>(),
        "tools": sorted(array(&manifest["tools"]).map(|t| text(&t["name"]))),
        "ui": sorted(ui_grants(manifest)),
        "credentials": sorted(credential_grants(manifest)),
    })
}

/// What `next` grants beyond `previous`.
fn new_grants(previous: &Value, next: &Value) -> Value {
    let only = |before: &Value, after: &Value| -> Value {
        array(after)
            .filter(|value| !array(before).any(|seen| seen == *value))
            .cloned()
            .collect()
    };
    let mut namespaces = Map::new();
    for (id, methods) in object(&next["namespaces"]) {
        let before = previous["namespaces"].get(id);
        let added = only(before.unwrap_or(&Value::Null), methods);
        if before.is_none() || array(&added).next().is_some() {
            namespaces.insert(id.clone(), added);
        }
    }
    let mut result = Map::new();
    for list in LISTS {
        result.insert(list.into(), only(&previous[list], &next[list]));
    }
    result.insert("namespaces".into(), namespaces.into());
    Value::Object(result)
}

fn item(kind: &str, text: String, broad: bool) -> Value {
    let mut item = json!({ "kind": kind, "text": text });
    if broad {
        item["broad"] = true.into();
    }
    item
}

/// Entries grouped by their first part, in first-seen order.
fn grouped(entries: impl Iterator<Item = (String, String)>) -> Vec<(String, Vec<String>)> {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    for (key, value) in entries {
        match groups.iter_mut().find(|(known, _)| *known == key) {
            Some((_, values)) => values.push(value),
            None => groups.push((key, vec![value])),
        }
    }
    groups
}

fn credential_items(credentials: &Value, manifest: &Value) -> Vec<Value> {
    let parts = array(credentials).map(|entry| {
        let entry = text(entry);
        let (kind, rest) = entry.split_once('|').unwrap_or((&entry, ""));
        (kind.to_owned(), rest.to_owned())
    });
    let mut items = Vec::new();
    for (kind, entries) in grouped(parts) {
        let data = &manifest["accounts"][&kind];
        let label = data["label"].as_str().unwrap_or(&kind);
        let values = |what: &str| -> Vec<&str> {
            entries
                .iter()
                .filter_map(|e| {
                    let (name, value) = e.split_once('|').unwrap_or((e, ""));
                    (name == what).then_some(value)
                })
                .collect()
        };
        let origins: Vec<String> = array(&data["origins"]).map(text).collect();
        let origins = match origins.join(", ") {
            list if list.is_empty() => "no origin".to_owned(),
            list => list,
        };
        match values("provider").first() {
            Some(&"code") => items.push(item(
                "account",
                format!("Runs its own code with your {label} credentials, also in the background to keep you signed in; they are sent only to {origins}"),
                true,
            )),
            Some(&"oauth2") => items.push(item(
                "account",
                format!("Signs in to your {label} with OAuth 2.0 and keeps it signed in, also in the background; the access token is sent only to {origins}"),
                false,
            )),
            _ if !values("code").is_empty() => items.push(item(
                "code",
                format!("The credential code of the {label} changed"),
                true,
            )),
            _ => {}
        }
        for origin in values("signin") {
            items.push(item(
                "network",
                format!("Connects to {origin} to sign in your {label} (the credential provider's own requests)"),
                false,
            ));
        }
        let scopes = values("scope");
        if !scopes.is_empty() {
            items.push(item(
                "account",
                format!("Asks for the scopes {} on your {label}", scopes.join(", ")),
                false,
            ));
        }
        if !values("identity").is_empty() {
            items.push(item(
                "account",
                format!("May share identity details of your {label} (such as a login or account id) with the extension"),
                false,
            ));
        }
    }
    items
}

fn platform_items(accounts: &Value) -> Vec<Value> {
    let uses = array(accounts).filter_map(|entry| {
        let rest = entry.as_str()?.strip_prefix("uses:")?;
        let (platform, scope) = rest.split_once(':').unwrap_or((rest, ""));
        Some((platform.to_owned(), scope.to_owned()))
    });
    grouped(uses)
        .into_iter()
        .map(|(platform, scopes)| {
            let scopes: Vec<String> = scopes.into_iter().filter(|s| !s.is_empty()).collect();
            let text = if scopes.is_empty() {
                format!("Uses your {platform} accounts")
            } else {
                format!(
                    "Uses your {platform} accounts with scopes {}",
                    scopes.join(", ")
                )
            };
            item("account", text, false)
        })
        .collect()
}

/// The `ExtensionConsentItem`s of a grant snapshot.
pub fn consent_items(grants: &Value, manifest: &Value) -> Vec<Value> {
    let mut items = Vec::new();
    for origin in array(&grants["network"]).map(text) {
        items.push(match origin.as_str() {
            "*" => item(
                "network",
                "Connects to any host on the internet (broad access)".into(),
                true,
            ),
            o if o.contains('*') => item(
                "network",
                format!("Connects to every host matching {o} (broad access)"),
                true,
            ),
            o => item("network", format!("Connects to {o}"), false),
        });
    }
    items.extend(platform_items(&grants["accounts"]));
    items.extend(credential_items(&grants["credentials"], manifest));
    for kind in array(&grants["accounts"]).map(text) {
        if kind.starts_with("uses:") {
            continue;
        }
        let label = manifest["accounts"][&kind]["label"]
            .as_str()
            .unwrap_or(&kind);
        let label = if label.to_ascii_lowercase().ends_with("account") {
            label.to_owned()
        } else {
            format!("{label} account")
        };
        items.push(item(
            "account",
            format!("Uses your {label} (account kind {kind})"),
            false,
        ));
    }
    for model in array(&grants["models"]).map(text) {
        let text = match model.as_str() {
            "vision" => "Uses a vision model".into(),
            "text" => "Uses a text model".into(),
            "image" => "Uses the image generation model".into(),
            other => format!("Uses {other}"),
        };
        items.push(item("model", text, false));
    }
    for grant in array(&grants["frame"]).map(text) {
        let text = match grant.as_str() {
            "chat.startConversation" => "Starts conversations in your project".into(),
            other => format!("Uses {other}"),
        };
        items.push(item("frame", text, false));
    }
    let tools: Vec<String> = array(&grants["tools"]).map(text).collect();
    if !tools.is_empty() {
        items.push(item(
            "tools",
            format!("Adds agent tools: {}", tools.join(", ")),
            false,
        ));
    }
    for (id, operations) in object(&grants["namespaces"]) {
        let operations: Vec<String> = array(operations).map(text).collect();
        let text = if operations.is_empty() {
            format!("Adds SDK namespace {id}")
        } else {
            format!(
                "Adds SDK namespace {id} (operations {})",
                operations.join(", ")
            )
        };
        items.push(item("namespace", text, false));
    }
    let label_of = |kind: &str, id: &str| {
        array(&manifest["ui"][kind])
            .find(|p| p["id"] == id)
            .and_then(|p| p["label"].as_str())
            .unwrap_or(id)
            .to_owned()
    };
    let mut previews: Vec<(String, Vec<String>, bool)> = Vec::new();
    for entry in array(&grants["ui"]).map(text) {
        let mut parts = entry.splitn(3, ':');
        let kind = parts.next().unwrap_or_default();
        let id = parts.next().unwrap_or_default();
        let rest = parts.next().unwrap_or_default();
        let ui = |text: String| item("ui", text, false);
        match kind {
            "previews" | "previews-edit" => {
                let at = previews.iter().position(|p| p.0 == id).unwrap_or_else(|| {
                    previews.push((id.to_owned(), Vec::new(), false));
                    previews.len() - 1
                });
                if kind == "previews" {
                    previews[at].1.push(rest.to_owned());
                } else {
                    previews[at].2 = true;
                }
            }
            "pages" => items.push(ui(format!(
                "Adds a page \"{}\" to the workbench",
                label_of("pages", id)
            ))),
            "panels" => items.push(ui(format!(
                "Adds a side panel \"{}\"",
                label_of("panels", id)
            ))),
            "themes" => items.push(ui(format!(
                "Adds the color theme \"{}\"",
                label_of("themes", id)
            ))),
            _ => {}
        }
    }
    for (id, types, custom) in previews {
        let label = label_of("previews", &id);
        let opens = if types.is_empty() {
            format!("Opens files as \"{label}\"")
        } else {
            format!("Opens {} files as \"{label}\"", types.join(", "))
        };
        let text = if custom {
            format!("{opens}; can change the file you open it with")
        } else {
            opens
        };
        items.push(item("ui", text, custom));
    }
    items
}

/// The `ExtensionConsent` to ask for. `previous`: what the user allowed before.
pub fn consent(manifest: &Value, content_hash: &str, previous: Option<&Value>) -> Value {
    let current = grant_snapshot(manifest);
    let update = previous.is_some();
    let grants = previous.map_or_else(|| current.clone(), |p| new_grants(p, &current));
    let mut items = consent_items(&grants, manifest);
    if items.is_empty() {
        let text = if manifest["personal"] == true && update {
            "The extension's code changed. Look at its files before you trust it"
        } else if manifest["personal"] == true {
            "Runs its own code in Nerve and uses your models, also when no agent works. Look at its files before you trust it"
        } else if update {
            "The extension's code changed; it asks for nothing new"
        } else {
            "Runs its own code; it asks for no network, account or tool access"
        };
        items.push(item("code", text.into(), false));
    }
    let lines: Vec<String> = items
        .iter()
        .map(|i| format!("- {}", i["text"].as_str().unwrap_or_default()))
        .collect();
    json!({
        "update": update,
        "contentHash": content_hash,
        "items": items,
        "text": lines.join("\n"),
    })
}
