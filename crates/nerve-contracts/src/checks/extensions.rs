//! Checks of extension manifests, account kinds, theme files and UI bridge
//! sizes.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::text;
use crate::shape::{Refine, matches};

pub(crate) fn account_field(field: &mut Value, refine: &mut Refine) {
    if field.get("kind").is_some() == field.get("platform").is_some() {
        refine.refine("An account field names either `kind` or `platform`.");
    }
}

/// The account dialog shows only these field types.
pub(crate) fn account_fields(fields: &mut Value, refine: &mut Refine) {
    for (key, field) in fields.as_object().into_iter().flatten() {
        let kind = text(field, "type");
        if !["boolean", "string", "number", "enum"].contains(&kind) {
            refine.at_path(
                &[json!(key), json!("type")],
                &format!(
                    "Account kinds cannot have {kind} fields: the account dialog cannot show them. Use string, number, boolean or enum."
                ),
            );
        }
    }
}

/// An `oauth2` kind sends its access token itself, and its endpoints and client
/// are declared.
fn oauth2(kind: &Value, provider: &Value, secrets: &[&str], refine: &mut Refine) {
    if kind.get("auth").is_some() {
        refine.at_path(
            &[json!("auth")],
            "A kind with an `oauth2` provider sends its access token as a bearer token; remove `auth`.",
        );
    }
    let mut problem = |key: &str, message: &str| {
        refine.at_path(&[json!("provider"), json!(key)], message);
    };
    let has = |key: &str| provider.get(key).is_some();
    let flow = |name: &str| match provider.get("flows").and_then(Value::as_array) {
        Some(flows) => flows.iter().any(|flow| flow == name),
        None => name == "authorization_code",
    };
    if !has("tokenUrl") && !has("discovery") {
        problem("tokenUrl", "Give `tokenUrl` or `discovery`.");
    }
    if flow("authorization_code") && !has("authorizationUrl") && !has("discovery") {
        problem(
            "authorizationUrl",
            "Give `authorizationUrl` or `discovery`.",
        );
    }
    if flow("device_code") && !has("deviceAuthorizationUrl") && !has("discovery") {
        problem(
            "deviceAuthorizationUrl",
            "Give `deviceAuthorizationUrl` or `discovery`.",
        );
    }
    let client_id = provider["clientIdField"].as_str().unwrap_or("clientId");
    if kind["fields"][client_id]["type"] != "string" {
        problem(
            "clientIdField",
            &format!(
                "The client id needs a string field '{client_id}' (give it a default to ship a client id)."
            ),
        );
    }
    let client_secret = provider["clientSecret"].as_str();
    if let Some(name) = client_secret
        && !secrets.contains(&name)
    {
        problem(
            "clientSecret",
            &format!("'{name}' is not one of the kind's secrets."),
        );
    }
    for name in secrets {
        if Some(*name) != client_secret {
            problem(
                "clientSecret",
                &format!(
                    "The secret '{name}' is not used: an oauth2 kind has only its client secret."
                ),
            );
        }
    }
}

/// An extension provider signs the requests itself: it needs the origins its
/// output may go to.
fn extension_provider(kind: &Value, refine: &mut Refine) {
    if kind.get("auth").is_some() {
        refine.at_path(
            &[json!("auth")],
            "A kind with `provider: \"extension\"` signs requests in its credential provider; remove `auth`.",
        );
    }
    if kind["origins"].as_array().is_none_or(Vec::is_empty) {
        refine.at_path(
            &[json!("origins")],
            "A kind with `provider: \"extension\"` needs `origins`: the credential is sent only there.",
        );
    }
}

/// Secrets are declared once, and every injection names one of them.
pub(crate) fn account_secrets(kind: &mut Value, refine: &mut Refine) {
    let secrets = kind.get("secrets").and_then(Value::as_object);
    if kind.get("secret").is_some() && secrets.is_some() {
        refine.at_path(
            &[json!("secrets")],
            "Declare either `secret` or `secrets`, not both.",
        );
    }
    let names: Vec<&str> = match secrets {
        Some(secrets) => secrets.keys().map(String::as_str).collect(),
        None if kind.get("secret").is_some() => vec!["secret"],
        None => Vec::new(),
    };
    match kind.get("provider") {
        Some(provider) if provider == "extension" => extension_provider(kind, refine),
        Some(provider) => oauth2(kind, provider, &names, refine),
        None if names.is_empty() => refine.at_path(
            &[json!("secret")],
            "An account kind needs a `secret` or at least one `secrets` entry.",
        ),
        None => {}
    }
    let injections = match kind.get("auth") {
        Some(Value::Array(list)) => list.iter().collect(),
        Some(auth) => vec![auth],
        None => Vec::new(),
    };
    let all = names.join(", ");
    for (index, auth) in injections.into_iter().enumerate() {
        let path = [json!("auth"), json!(index), json!("secret")];
        match auth["secret"].as_str() {
            None if names.len() > 1 => refine.at_path(
                &path,
                &format!("Name the secret this injection uses ({all})."),
            ),
            Some(secret) if !names.contains(&secret) => refine.at_path(
                &path,
                &format!("'{secret}' is not one of the kind's secrets ({all})."),
            ),
            _ => {}
        }
    }
}

/// The build puts the frame of a contribution at `ui/<id>/index.html`.
fn entry(item: &Value, refine: &mut Refine, message: &str) {
    if text(item, "entry") != format!("ui/{}/index.html", text(item, "id")) {
        refine.at_path(&[json!("entry")], message);
    }
}

pub(crate) fn preview_entry(item: &mut Value, refine: &mut Refine) {
    entry(item, refine, "must be ui/<id>/index.html");
}

pub(crate) fn page_entry(item: &mut Value, refine: &mut Refine) {
    entry(item, refine, "page entry must be ui/<id>/index.html");
}

pub(crate) fn panel_entry(item: &mut Value, refine: &mut Refine) {
    entry(item, refine, "panel entry must be ui/<id>/index.html");
}

pub(crate) fn theme_path(theme: &mut Value, refine: &mut Refine) {
    if text(theme, "file") != format!("themes/{}.json", text(theme, "id")) {
        refine.at_path(&[json!("file")], "must be themes/<id>.json");
    }
}

pub(crate) fn unique_ids(list: &mut Value, refine: &mut Refine) {
    let mut seen = HashSet::new();
    let items = list.as_array().into_iter().flatten();
    if !items.map(|item| text(item, "id")).all(|id| seen.insert(id)) {
        refine.refine("ids must be unique");
    }
}

pub(crate) fn credential_operations(list: &mut Value, refine: &mut Refine) {
    let has = |name: &str| {
        list.as_array()
            .is_some_and(|list| list.iter().any(|item| item == name))
    };
    if !has("signIn") || !has("apply") {
        refine.refine("A credential provider must implement signIn and apply.");
    }
}

/// A CSS colour in a safe form: hex, or a colour function of plain numbers.
pub(crate) fn theme_color(value: &mut Value, refine: &mut Refine) {
    const HEX: &str = r"^#(?:[0-9a-fA-F]{3,4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$";
    // Matched against the lowercased value: the reference ignores case.
    const FUNCTION: &str = r"^(?:rgba?|hsla?|hwb|lab|lch|oklab|oklch)\(\s*[0-9.+\-%/,\s]*(?:(?:deg|rad|grad|turn|none|e)[0-9.+\-%/,\s]*)*\)$";
    let Some(color) = value.as_str() else {
        return;
    };
    if !matches(HEX, color) && !matches(FUNCTION, &color.to_ascii_lowercase()) {
        refine.refine(
            "must be a hex colour or an rgb/hsl/hwb/lab/lch/oklab/oklch function with plain numbers",
        );
    }
}

/// `TextEncoder().encode(JSON.stringify(value)).length`.
fn json_bytes(value: &Value) -> usize {
    nerve_compat::json::stringify(value).map_or(0, |text| text.len())
}

pub(crate) fn call_args_size(value: &mut Value, refine: &mut Refine) {
    if json_bytes(value) > 1024 * 1024 {
        refine.refine("args are too large");
    }
}

pub(crate) fn store_value_size(value: &mut Value, refine: &mut Refine) {
    if json_bytes(value) > 4 * 1024 * 1024 {
        refine.refine("value is too large");
    }
}
