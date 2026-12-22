//! The account dialog generated from a kind (the web's `account-form.ts` and
//! `validateAccountInput`/`validateField` of `contracts`).

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::model::{Account, AccountKind, Field, FieldType};

/// What a non-secret input holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    Text(String),
    Switch(bool),
}

/// What the dialog's inputs start with: the account's values, or the kind's
/// defaults. Secrets are never filled from a stored account.
pub fn initial_fields(
    kind: &AccountKind,
    account: Option<&Account>,
) -> Vec<(String, Field, Input)> {
    kind.own_fields()
        .into_iter()
        .map(|(key, field)| {
            let value = match account {
                Some(account) => account.fields.get(&key).cloned(),
                None => field.default.clone(),
            };
            let input = if field.kind == FieldType::Boolean {
                Input::Switch(value == Some(Value::Bool(true)))
            } else {
                Input::Text(match value {
                    Some(Value::String(text)) => text,
                    Some(Value::Null) | None => String::new(),
                    Some(other) => other.to_string(),
                })
            };
            (key, field, input)
        })
        .collect()
}

/// `acme.atlassian.net` is accepted as `https://acme.atlassian.net`.
fn with_scheme(value: &str) -> String {
    let text = value.trim();
    let has_scheme = text.split_once("://").is_some_and(|(scheme, _)| {
        scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
    });
    if text.is_empty() || has_scheme {
        text.to_string()
    } else {
        format!("https://{text}")
    }
}

/// An HTTP(S) URL without credentials, query or fragment, as the daemon
/// stores it.
fn server_url(value: &str) -> Option<String> {
    let mut url = url::Url::parse(value.trim()).ok()?;
    let allowed = matches!(url.scheme(), "http" | "https")
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none_or(str::is_empty)
        && url.fragment().is_none_or(str::is_empty);
    if !allowed {
        return None;
    }
    if !url.path().ends_with('/') {
        let path = format!("{}/", url.path());
        url.set_path(&path);
    }
    Some(url.to_string())
}

/// `None`: the value is blank and left out.
fn checked(field: &Field, input: &Input) -> Result<Option<Value>, String> {
    let text = match input {
        Input::Switch(on) => return Ok(Some(Value::Bool(*on))),
        Input::Text(text) => text,
    };
    if field.kind == FieldType::Number {
        if text.trim().is_empty() {
            return Ok(None);
        }
        let number = text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .ok_or("Expected a number.")?;
        if let Some(min) = field.min
            && number < min
        {
            return Err(format!("At least {min}."));
        }
        if let Some(max) = field.max
            && number > max
        {
            return Err(format!("At most {max}."));
        }
        let value = if number.fract() == 0. && number.abs() < 1e15 {
            Value::from(number as i64)
        } else {
            Value::from(number)
        };
        return Ok(Some(value));
    }
    let url = field.format.as_deref() == Some("url");
    let text = if url { with_scheme(text) } else { text.clone() };
    if text.is_empty() {
        return Ok(None);
    }
    if field.kind == FieldType::Enum {
        return field
            .options
            .iter()
            .any(|o| o.value == text)
            .then(|| Some(Value::String(text.clone())))
            .ok_or_else(|| "Not one of the offered options.".to_string());
    }
    let text = text.trim();
    if let Some(max) = field.max_length
        && text.encode_utf16().count() > max
    {
        return Err(format!("At most {max} characters."));
    }
    let text = if url {
        // Account URLs are origins that templates extend.
        server_url(text)
            .ok_or("Use an HTTP(S) URL without credentials, query parameters, or fragments.")?
            .trim_end_matches('/')
            .to_string()
    } else {
        text.to_string()
    };
    Ok((!text.is_empty()).then_some(Value::String(text)))
}

#[derive(Debug, PartialEq)]
pub struct Submission {
    pub name: String,
    pub fields: Map<String, Value>,
    /// The secrets to store; a name left out keeps the stored one.
    pub secrets: BTreeMap<String, String>,
}

/// Checks the form against its kind. `stored` says whether the account already
/// has its secrets.
pub fn submit(
    kind: &AccountKind,
    name: &str,
    inputs: &[(String, Field, Input)],
    secrets: &[(String, String)],
    stored: bool,
) -> Result<Submission, String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("Enter an account name.".to_string());
    }
    if name.encode_utf16().count() > 128 {
        return Err("The account name is too long.".to_string());
    }
    let mut fields = Map::new();
    for (key, field, input) in inputs {
        let value = checked(field, input).map_err(|e| format!("{}: {e}", field.label))?;
        if let Some(value) = value {
            fields.insert(key.clone(), value);
        }
    }
    let mut typed = BTreeMap::new();
    for (name, field) in kind.secret_fields() {
        let value = secrets
            .iter()
            .find(|(n, _)| *n == name)
            .map_or("", |(_, v)| v.trim());
        if !value.is_empty() {
            typed.insert(name, value.to_string());
        } else if !stored {
            return Err(format!("Enter the {}.", field.label));
        }
    }
    Ok(Submission {
        name,
        fields,
        secrets: typed,
    })
}

/// Only a ready account of a kind with a test hook can be tested.
pub fn can_test(kind: &AccountKind, account: &Account) -> bool {
    kind.test && account.state == "ready"
}

/// What a connection test found (the web's `accountHealthBadge`), and whether
/// it needs attention.
pub fn health_label(status: &str) -> (&'static str, bool) {
    match status {
        "verified" => ("Verified", false),
        "rejected" => ("Credentials rejected", true),
        "restricted" => ("Access restricted", true),
        "unavailable" => ("Not available", false),
        "unreachable" => ("Couldn’t check", true),
        _ => ("Not checked", false),
    }
}

/// Splits help text so `http(s)` URLs can be links; trailing punctuation stays
/// text. `true`: a link.
pub fn help_parts(help: &str) -> Vec<(String, bool)> {
    let mut parts = Vec::new();
    let mut last = 0;
    let mut from = 0;
    while let Some(found) = help[from..].find("http") {
        let start = from + found;
        let rest = &help[start..];
        if !rest.starts_with("http://") && !rest.starts_with("https://") {
            from = start + 4;
            continue;
        }
        let end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"'))
            .unwrap_or(rest.len());
        let url = rest[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', ')']);
        if start > last {
            parts.push((help[last..start].to_string(), false));
        }
        parts.push((url.to_string(), true));
        last = start + url.len();
        from = start + end;
    }
    if last < help.len() {
        parts.push((help[last..].to_string(), false));
    }
    parts
}

#[cfg(test)]
#[path = "tests/account_form.rs"]
mod tests;
