//! Subscription usage of the providers signed in with OAuth: Anthropic and Codex time
//! windows, Copilot monthly allowances. Refreshed when a client asks, at most once per
//! provider in 30 s. Port of `domains/usage/`.

mod fetch;
mod parse;
mod service;

pub use parse::{
    Overage, Quota, Usage, UsageProvider, copilot_api_host, parse_anthropic, parse_codex,
    parse_copilot,
};
pub use service::{CopilotToken, Endpoints, UsageCredentials, UsageService};
