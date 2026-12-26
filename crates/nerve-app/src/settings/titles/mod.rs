//! General › Titles (the web's `views/pages/titles`): whether a model may
//! name new conversations, and which.

pub mod page;

use nerve_client::contracts::ModelInfo;

use crate::composer::settings::ModelRef;

/// A copy of the contracts' `TITLE_TEST_PROMPT`: what the daemon's test
/// sends. A test holds the two together.
const SAMPLE_PROMPT: &str = "Can you look at why the websocket reconnect backoff never resets after a successful reconnect?";

/// Whether a model can write a title.
fn compatible(model: &ModelInfo) -> bool {
    model.faux != Some(true)
        && model.input.iter().any(|i| i.to_string() == "text")
        && model.max_output_tokens > 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Off,
    NoModel,
    Unavailable,
    Ready,
}

/// `models` are those of connected providers.
fn status(enabled: bool, chosen: Option<&ModelRef>, models: &[&ModelInfo]) -> Status {
    let Some(chosen) = chosen.filter(|_| enabled) else {
        return if enabled {
            Status::NoModel
        } else {
            Status::Off
        };
    };
    let usable = models
        .iter()
        .any(|m| m.provider == chosen.provider && m.model_id == chosen.model_id && compatible(m));
    if usable {
        Status::Ready
    } else {
        Status::Unavailable
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
