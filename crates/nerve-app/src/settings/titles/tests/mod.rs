use nerve_client::contracts::ModelInfo;
use serde_json::json;

use super::*;

fn model(input: &str, max_output: u64, faux: bool) -> ModelInfo {
    serde_json::from_value(json!({
        "provider": "test", "modelId": "text", "name": "Text", "label": "Text",
        "reasoning": false, "supportedThinkingLevels": ["off"], "input": [input],
        "contextWindow": 1000, "maxOutputTokens": max_output, "faux": faux,
    }))
    .unwrap()
}

#[test]
fn title_models_must_write_text() {
    assert!(compatible(&model("text", 100, false)));
    assert!(!compatible(&model("image", 100, false)));
    assert!(!compatible(&model("text", 0, false)));
    assert!(!compatible(&model("text", 100, true)));
}

#[test]
fn status_follows_the_switch_the_choice_and_availability() {
    let text = model("text", 100, false);
    let chosen = ModelRef {
        provider: "test".into(),
        model_id: "text".into(),
    };
    assert_eq!(status(false, Some(&chosen), &[&text]), Status::Off);
    assert_eq!(status(true, None, &[&text]), Status::NoModel);
    assert_eq!(status(true, Some(&chosen), &[]), Status::Unavailable);
    assert_eq!(status(true, Some(&chosen), &[&text]), Status::Ready);
}

#[test]
fn the_sample_prompt_is_the_one_the_daemon_sends() {
    // `CONVERSATION_TITLE_SAMPLE_PROMPT` of the contracts, which the daemon's
    // "Test" also sends.
    let sent = include_str!("fixtures/sample-prompt.txt");
    assert_eq!(SAMPLE_PROMPT, sent.trim_end());
}
