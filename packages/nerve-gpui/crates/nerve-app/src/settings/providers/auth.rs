//! Which providers a dialog offers and how one authenticates (the web's
//! `provider-auth-routing`, `provider-profiles` and `subscription-label`).

use serde::Deserialize;

/// `AuthProviderMetadata` of `auth.providers.list`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Provider {
    pub provider: String,
    pub display_name: String,
    pub supports_api_key: bool,
    pub supports_o_auth: bool,
    pub oauth_name: Option<String>,
    pub configured: bool,
    /// `api_key` or `oauth`.
    pub credential_type: Option<String>,
    pub env_var: Option<String>,
    pub warning: Option<String>,
}

impl Provider {
    pub fn has(&self, credential: &str) -> bool {
        self.configured && self.credential_type.as_deref() == Some(credential)
    }
}

/// Which button opened the dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogKind {
    OAuth,
    ApiKey,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthRoute {
    OAuth,
    ApiKey,
}

pub fn supports_dialog_kind(provider: &Provider, kind: DialogKind) -> bool {
    match kind {
        DialogKind::OAuth => provider.supports_o_auth,
        DialogKind::ApiKey => provider.supports_api_key,
    }
}

/// A connected provider is offered only to replace the other kind of
/// credential.
pub fn available_for_dialog(provider: &Provider, kind: DialogKind) -> bool {
    supports_dialog_kind(provider, kind)
        && (!provider.configured
            || provider.credential_type.as_deref()
                != Some(match kind {
                    DialogKind::OAuth => "oauth",
                    DialogKind::ApiKey => "api_key",
                }))
}

/// Each section's button names its method, so there is nothing to ask.
pub fn route(kind: DialogKind) -> AuthRoute {
    match kind {
        DialogKind::OAuth => AuthRoute::OAuth,
        DialogKind::ApiKey => AuthRoute::ApiKey,
    }
}

/// Search terms of a provider choice, familiar product names included.
pub fn search_keywords(id: &str, label: &str) -> Vec<String> {
    const ALIASES: [(&[&str], &str); 5] = [
        (&["anthropic", "claude"], "Anthropic Claude"),
        (&["openai", "codex"], "OpenAI Codex ChatGPT"),
        (&["google", "gemini", "vertex"], "Google Gemini Vertex"),
        (&["amazon", "bedrock"], "Amazon AWS Bedrock"),
        (&["github", "copilot"], "GitHub Copilot"),
    ];
    let text = format!("{id} {label}").to_lowercase();
    let mut words = vec![
        id.to_string(),
        label.to_string(),
        id.replace(['-', '_', ':'], " "),
    ];
    words.extend(
        ALIASES
            .iter()
            .filter(|(patterns, _)| patterns.iter().any(|p| text.contains(p)))
            .map(|(_, alias)| alias.to_string()),
    );
    words
}

/// The choices by name, under `Connected` and `Available`.
pub fn provider_choices<'a>(providers: &[&'a Provider]) -> Vec<(&'static str, Vec<&'a Provider>)> {
    let mut sorted = providers.to_vec();
    sorted.sort_by_key(|p| p.display_name.to_lowercase());
    ["Connected", "Available"]
        .into_iter()
        .map(|group| {
            let members = sorted
                .iter()
                .filter(|p| p.configured == (group == "Connected"))
                .copied()
                .collect::<Vec<_>>();
            (group, members)
        })
        .filter(|(_, members)| !members.is_empty())
        .collect()
}

/// A subscription row's title is the provider's name, so its account label
/// does not repeat it.
pub fn subscription_label(display_name: &str, oauth_name: Option<&str>) -> Option<String> {
    let account = oauth_name?.trim();
    let title = display_name.trim().to_lowercase();
    if account.is_empty() || account.to_lowercase() == title {
        return None;
    }
    if let Some((outside, inside)) = account
        .strip_suffix(')')
        .and_then(|rest| rest.split_once('('))
    {
        let outside = outside.trim().to_lowercase();
        let inside = inside.trim();
        if !inside.is_empty()
            && !outside.is_empty()
            && (title.starts_with(&outside) || outside.starts_with(&title))
        {
            return Some(inside.to_string());
        }
    }
    Some(account.to_string())
}

#[cfg(test)]
#[path = "tests/auth.rs"]
mod tests;
