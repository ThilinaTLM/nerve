//! One encoder per wire format: a scripted reply as server-sent events.

mod anthropic;
mod completions;
mod google;
mod responses;

use serde_json::Value;

use super::script::Reply;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Api {
    Completions,
    Responses,
    Anthropic,
    Google,
}

impl Api {
    /// By the path each client library posts to.
    pub fn of_path(path: &str) -> Option<Self> {
        if path.ends_with("/chat/completions") {
            Some(Self::Completions)
        } else if path.ends_with("/responses") {
            Some(Self::Responses)
        } else if path.ends_with("/messages") {
            Some(Self::Anthropic)
        } else if path.contains(":streamGenerateContent") {
            Some(Self::Google)
        } else {
            None
        }
    }
}

/// The stream events of a reply, and how many of them end at the first delta.
#[derive(Debug, Default)]
pub struct Stream {
    pub events: Vec<String>,
    pub first_delta: usize,
}

impl Stream {
    fn data(&mut self, value: Value) {
        self.events.push(format!("data: {value}\n\n"));
    }

    fn typed(&mut self, value: Value) {
        let kind = value["type"].as_str().unwrap_or_default().to_owned();
        self.events
            .push(format!("event: {kind}\ndata: {value}\n\n"));
    }

    fn delta_sent(&mut self) {
        if self.first_delta == 0 {
            self.first_delta = self.events.len();
        }
    }
}

pub fn encode(api: Api, model: &str, reply: &Reply) -> Stream {
    if let Some(raw) = &reply.raw {
        return Stream {
            events: raw.clone(),
            first_delta: 1,
        };
    }
    match api {
        Api::Completions => completions::encode(model, reply),
        Api::Responses => responses::encode(model, reply),
        Api::Anthropic => anthropic::encode(model, reply),
        Api::Google => google::encode(model, reply),
    }
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
