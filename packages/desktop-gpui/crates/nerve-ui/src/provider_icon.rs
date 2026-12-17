//! Provider marks for model pickers: the port of the web app's
//! `providerMarkId` (`workbench-app/.../model-picker/provider-marks.ts`).

use crate::icon::IconName;

/// Provider ids that name a mark directly.
const EXACT: &[(&str, IconName)] = &[
    ("anthropic", IconName::ProviderAnthropic),
    ("openai", IconName::ProviderOpenAi),
    ("github-copilot", IconName::ProviderGithubCopilot),
    ("deepseek", IconName::ProviderDeepseek),
    ("gemini", IconName::ProviderGemini),
    ("kimi", IconName::ProviderKimi),
    ("openrouter", IconName::ProviderOpenrouter),
    ("grok", IconName::ProviderGrok),
    ("meta", IconName::ProviderMeta),
    ("azure", IconName::ProviderAzure),
    ("google-cloud", IconName::ProviderGoogleCloud),
    ("aws", IconName::ProviderAws),
    ("mistral", IconName::ProviderMistral),
    ("xai", IconName::ProviderXai),
    ("qwen", IconName::ProviderQwen),
    ("ollama", IconName::ProviderOllama),
    ("cerebras", IconName::ProviderCerebras),
    ("perplexity", IconName::ProviderPerplexity),
    ("huggingface", IconName::ProviderHuggingface),
    ("vercel", IconName::ProviderVercel),
    ("fireworks", IconName::ProviderFireworks),
    ("cohere", IconName::ProviderCohere),
    ("minimax", IconName::ProviderMinimax),
];

/// Family prefixes, first match wins (order matters: `google-vertex` before
/// `google`).
const FAMILIES: &[(&str, IconName)] = &[
    ("azure", IconName::ProviderAzure),
    ("openai", IconName::ProviderOpenAi),
    ("anthropic", IconName::ProviderAnthropic),
    ("github-copilot", IconName::ProviderGithubCopilot),
    ("copilot", IconName::ProviderGithubCopilot),
    ("google-vertex", IconName::ProviderGoogleCloud),
    ("vertex", IconName::ProviderGoogleCloud),
    ("google", IconName::ProviderGemini),
    ("gemini", IconName::ProviderGemini),
    ("amazon", IconName::ProviderAws),
    ("aws", IconName::ProviderAws),
    ("bedrock", IconName::ProviderAws),
    ("kimi", IconName::ProviderKimi),
    ("moonshot", IconName::ProviderKimi),
    ("xai", IconName::ProviderXai),
    ("grok", IconName::ProviderGrok),
    ("meta", IconName::ProviderMeta),
    ("llama", IconName::ProviderMeta),
    ("qwen", IconName::ProviderQwen),
    ("alibaba", IconName::ProviderQwen),
    ("dashscope", IconName::ProviderQwen),
    ("vercel", IconName::ProviderVercel),
    ("minimax", IconName::ProviderMinimax),
    ("mistral", IconName::ProviderMistral),
    ("deepseek", IconName::ProviderDeepseek),
    ("openrouter", IconName::ProviderOpenrouter),
    ("ollama", IconName::ProviderOllama),
    ("cerebras", IconName::ProviderCerebras),
    ("perplexity", IconName::ProviderPerplexity),
    ("huggingface", IconName::ProviderHuggingface),
    ("fireworks", IconName::ProviderFireworks),
    ("cohere", IconName::ProviderCohere),
];

/// The mark for a provider: exact id, then family prefix, else the generic
/// `Boxes` glyph. `model_id` is unused by the web lookup too; it is part of
/// the signature so callers need not change if matching ever uses it.
pub fn provider_icon(provider: &str, _model_id: &str) -> IconName {
    let id = provider.to_lowercase();
    EXACT
        .iter()
        .find(|(key, _)| *key == id)
        .or_else(|| FAMILIES.iter().find(|(prefix, _)| id.starts_with(prefix)))
        .map_or(IconName::Boxes, |(_, icon)| *icon)
}

#[cfg(test)]
#[path = "tests/provider_icon.rs"]
mod tests;
