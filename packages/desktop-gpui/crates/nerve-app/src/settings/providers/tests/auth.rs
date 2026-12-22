use super::*;

fn provider(api_key: bool, oauth: bool) -> Provider {
    Provider {
        provider: "example".into(),
        display_name: "Example".into(),
        supports_api_key: api_key,
        supports_o_auth: oauth,
        ..Provider::default()
    }
}

fn configured(credential: &str) -> Provider {
    Provider {
        configured: true,
        credential_type: Some(credential.into()),
        ..provider(true, true)
    }
}

#[test]
fn dual_capability_providers_are_offered_by_both_dialogs() {
    let dual = provider(true, true);
    assert!(supports_dialog_kind(&dual, DialogKind::ApiKey));
    assert_eq!(route(DialogKind::ApiKey), AuthRoute::ApiKey);
    assert_eq!(route(DialogKind::OAuth), AuthRoute::OAuth);
    assert!(!supports_dialog_kind(
        &provider(false, true),
        DialogKind::ApiKey
    ));
}

#[test]
fn only_the_other_credential_type_can_be_replaced() {
    let oauth = configured("oauth");
    let key = configured("api_key");
    assert!(available_for_dialog(&oauth, DialogKind::ApiKey));
    assert!(!available_for_dialog(&oauth, DialogKind::OAuth));
    assert!(available_for_dialog(&key, DialogKind::OAuth));
    assert!(!available_for_dialog(&key, DialogKind::ApiKey));
}

#[test]
fn choices_are_grouped_by_connection_and_findable_by_family() {
    let codex = Provider {
        provider: "openai-codex".into(),
        display_name: "OpenAI Codex".into(),
        ..provider(false, true)
    };
    let anthropic = Provider {
        provider: "anthropic".into(),
        display_name: "Anthropic".into(),
        configured: true,
        ..provider(true, true)
    };
    let groups: Vec<_> = provider_choices(&[&codex, &anthropic])
        .into_iter()
        .map(|(group, list)| (group, list[0].provider.clone()))
        .collect();
    assert_eq!(
        groups,
        [
            ("Connected", "anthropic".to_string()),
            ("Available", "openai-codex".to_string())
        ]
    );
    let has = |id, label, word: &str| search_keywords(id, label).iter().any(|k| k == word);
    assert!(has("amazon-bedrock", "Bedrock", "Amazon AWS Bedrock"));
    assert!(has(
        "google-gemini-cli",
        "Gemini CLI",
        "Google Gemini Vertex"
    ));
    assert_eq!(
        search_keywords("my-server", "Local server"),
        ["my-server", "Local server", "my server"]
    );
}

#[test]
fn a_subscription_label_drops_what_the_title_says() {
    let label = |title, name| subscription_label(title, Some(name));
    assert_eq!(
        label("Anthropic", "Anthropic (Claude Pro/Max)").as_deref(),
        Some("Claude Pro/Max")
    );
    assert_eq!(
        label("OpenAI Codex", "OpenAI (ChatGPT Plus/Pro)").as_deref(),
        Some("ChatGPT Plus/Pro")
    );
    assert_eq!(label("OpenRouter", "openrouter"), None);
    assert_eq!(
        label("Anthropic", "person@example.com").as_deref(),
        Some("person@example.com")
    );
    assert_eq!(
        label("Anthropic", "Acme Corp (Team)").as_deref(),
        Some("Acme Corp (Team)")
    );
    assert_eq!(subscription_label("Anthropic", None), None);
    assert_eq!(label("Anthropic", "  "), None);
}
