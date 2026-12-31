use super::*;

#[test]
fn a_short_name_keeps_the_model_and_its_version() {
    for (name, short) in [
        ("Claude Opus 4.5", "Claude Opus 4.5"),
        ("Anthropic: Claude Opus 4.5 (latest)", "Claude Opus 4.5"),
        ("DeepSeek V4.1 Flash 1214", "DeepSeek V4.1 Flash"),
        ("openai/gpt-5.2-codex", "gpt-5.2-codex"),
        ("claude-opus-4-5-20251101", "claude-opus-4-5"),
        ("Select model", "Select model"),
        ("2025", "2025"),
    ] {
        assert_eq!(short_model_name(name), short);
    }
}
