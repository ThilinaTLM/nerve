use super::*;

#[test]
fn exact_ids_and_case() {
    assert_eq!(provider_icon("anthropic", ""), IconName::ProviderAnthropic);
    assert_eq!(
        provider_icon("Google-Cloud", ""),
        IconName::ProviderGoogleCloud
    );
    assert_eq!(provider_icon("grok", ""), IconName::ProviderGrok);
}

#[test]
fn family_prefixes() {
    assert_eq!(
        provider_icon("openai-codex", "gpt"),
        IconName::ProviderOpenAi
    );
    assert_eq!(
        provider_icon("google-gemini-cli", ""),
        IconName::ProviderGemini
    );
    assert_eq!(
        provider_icon("google-vertex-ai", ""),
        IconName::ProviderGoogleCloud
    );
    assert_eq!(provider_icon("amazon-bedrock", ""), IconName::ProviderAws);
    assert_eq!(provider_icon("xai-beta", ""), IconName::ProviderXai);
    assert_eq!(provider_icon("moonshotai", ""), IconName::ProviderKimi);
}

#[test]
fn unknown_provider_falls_back() {
    assert_eq!(provider_icon("acme", "x"), IconName::Boxes);
}
