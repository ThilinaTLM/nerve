use super::*;

fn builtin(id: &str, supports_api_key: bool, oauth: Option<&str>) -> BuiltinProvider {
    BuiltinProvider {
        id: id.to_owned(),
        name: id.to_uppercase(),
        supports_api_key,
        oauth_name: oauth.map(str::to_owned),
    }
}

#[test]
fn lists_the_union_and_hides_providers_without_a_way_in() {
    let providers = [
        builtin("openai", true, None),
        builtin("anthropic", true, Some("Claude Pro")),
        builtin("bedrock", false, None),
        builtin("openai-codex", false, Some("ChatGPT")),
    ];
    let custom = BTreeMap::from([("my.local".to_owned(), "Local".to_owned())]);
    let named = ["anthropic".to_owned(), "gone".to_owned()];
    let stored = HashMap::from([("anthropic".to_owned(), CredentialType::Oauth)]);
    let checked = HashMap::from([("openai".to_owned(), "api_key".to_owned())]);
    let items = list(&providers, &custom, &named, &stored, &checked);
    let ids: Vec<_> = items.iter().map(|item| item.provider.as_str()).collect();
    assert_eq!(
        ids,
        ["anthropic", "gone", "my.local", "openai", "openai-codex"]
    );
    assert_eq!(items[0].warning, Some(ANTHROPIC_WARNING));
    assert_eq!(items[0].credential_type.as_deref(), Some("oauth"));
    assert!(!items[1].configured && items[1].credential_type.is_none());
    assert_eq!(items[2].display_name, "Local");
    assert_eq!(items[2].env_var.as_deref(), Some("MY_LOCAL_API_KEY"));
    assert!(items[3].configured);
    assert_eq!(items[3].warning, Some(OPENAI_WARNING));
    assert_eq!(
        (items[4].env_var.clone(), items[4].configured),
        (None, false)
    );
}

#[test]
fn reads_the_account_id_from_the_token() {
    let token = |claims: &str| format!("h.{}.s", base64::encode_url(claims.as_bytes()));
    let claims = r#"{"https://api.openai.com/auth":{"chatgpt_account_id":"acc"}}"#;
    assert_eq!(chatgpt_account_id(&token(claims)).as_deref(), Some("acc"));
    assert_eq!(chatgpt_account_id(&token("{}")), None);
    assert_eq!(chatgpt_account_id("opaque"), None);
    assert_eq!(env_var_name("google"), "GEMINI_API_KEY");
}
