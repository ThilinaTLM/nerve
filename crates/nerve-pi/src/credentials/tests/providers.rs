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

/// Cases of `test/adapters/http/auth.test.ts`. Its stored-token and replaced-kind cases are
/// in `store.rs`, Copilot's request routing in the sidecar's `auth.test.ts`.
#[test]
fn openai_warns_before_and_after_connecting_and_codex_does_not() {
    let providers = [
        builtin("openai", true, Some("ChatGPT")),
        builtin("openai-codex", false, Some("ChatGPT")),
    ];
    let listed = |stored: &HashMap<String, CredentialType>| {
        list(&providers, &BTreeMap::new(), &[], stored, &HashMap::new())
    };
    let before = listed(&HashMap::new());
    let warning = before[0].warning.unwrap();
    assert!(warning.contains("Voice input and image generation aren\u{2019}t supported"));
    assert!(warning.contains("Use the OpenAI Codex option instead"));
    assert!(before[0].supports_oauth && before[0].supports_api_key);
    assert!(before[1].supports_oauth);
    assert_eq!(before[1].warning, None);
    let after = listed(&HashMap::from([(
        "openai".to_owned(),
        CredentialType::Oauth,
    )]));
    assert!(after[0].configured);
    assert_eq!(after[0].credential_type.as_deref(), Some("oauth"));
    assert_eq!(after[0].warning, Some(warning));
}

struct Host;

impl crate::sidecar::SidecarHost for Host {
    fn request(
        &self,
        _: String,
        _: serde_json::Value,
        _: tokio_util::sync::CancellationToken,
    ) -> crate::sidecar::HostFuture<'_> {
        Box::pin(async { Ok(serde_json::json!(null)) })
    }
}

#[tokio::test]
async fn every_subscription_provider_of_the_catalog_is_offered() {
    let (_bundle, config) = crate::test_support::real_sidecar();
    let sidecar = crate::sidecar::Sidecar::start(config, Arc::new(Host));
    let cancel = tokio_util::sync::CancellationToken::new();
    let result = sidecar
        .call("catalog.get", serde_json::json!({}), cancel)
        .await
        .unwrap();
    sidecar.shutdown().await;
    let snapshot = crate::catalog::Snapshot::parse(&result);
    let custom = BTreeMap::new();
    let items = list(
        snapshot.providers(),
        &custom,
        &[],
        &HashMap::new(),
        &HashMap::new(),
    );
    let mut subscriptions: Vec<_> = items
        .iter()
        .filter(|item| item.supports_oauth)
        .map(|item| item.provider.as_str())
        .collect();
    subscriptions.sort_unstable();
    assert_eq!(
        subscriptions,
        [
            "anthropic",
            "github-copilot",
            "kimi-coding",
            "meta",
            "openai",
            "openai-codex",
            "openrouter",
            "radius",
            "xai",
        ]
    );
}
