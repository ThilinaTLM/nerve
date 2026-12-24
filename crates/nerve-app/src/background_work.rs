//! How a conversation's sub-agents and background commands read wherever
//! they are listed: the working row's chips and the composer's lists.

use gpui::App;
use nerve_client::contracts::ConversationSummary;

use crate::composer::settings::{ModelRef, ThinkingLevel};
use crate::composer::state::ComposerState;
use crate::relative_time::now_ms;
use crate::transcript::activity::format_elapsed_clock;
use crate::views::composer::ComposerHost;
use crate::views::model_picker::model_name;

/// More of a command than any list has room for.
const SUMMARY_CHARS: usize = 160;

/// The model and reasoning level a sub-agent runs with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentModel {
    model: ModelRef,
    level: Option<ThinkingLevel>,
}

impl AgentModel {
    pub fn of(summary: &ConversationSummary) -> Option<Self> {
        let model = summary.model.as_ref()?;
        Some(Self {
            model: ModelRef {
                provider: model.provider.clone(),
                model_id: model.model_id.clone(),
            },
            level: summary
                .reasoning_level
                .and_then(|level| ThinkingLevel::from_key(&level.to_string())),
        })
    }

    /// "Opus 5.6 med".
    pub fn label(&self, state: &ComposerState) -> String {
        let name = state
            .model_info(&self.model)
            .map_or_else(|| self.model.model_id.clone(), model_name);
        let name = name.strip_prefix("Claude ").unwrap_or(&name);
        match self.level.and_then(ThinkingLevel::word) {
            Some(level) => format!("{name} {level}"),
            None => name.to_string(),
        }
    }
}

/// When a sub-agent began its current work: its lead's last prompt.
pub fn agent_since(summary: &ConversationSummary) -> &str {
    summary
        .last_parent_prompt_at
        .as_ref()
        .and_then(Option::as_deref)
        .unwrap_or(&summary.created_at)
}

/// A sub-agent's model for a tooltip, by the composer's catalog.
pub fn model_label(model: Option<&AgentModel>, cx: &App) -> Option<String> {
    let state = ComposerHost::state(cx)?;
    Some(model?.label(state.read(cx)))
}

/// The time a run has taken so far.
pub fn running_time(since_ms: Option<i64>) -> Option<String> {
    since_ms.map(|since| format_elapsed_clock(now_ms() - since))
}

/// A tooltip: a sub-agent's name or a whole command, then its model and time.
pub fn tip(title: &str, model: Option<String>, time: Option<String>) -> String {
    let facts: Vec<String> = model.into_iter().chain(time).collect();
    if facts.is_empty() {
        title.to_string()
    } else {
        format!("{title}\n{}", facts.join(" · "))
    }
}

/// The part of a command that says what it does: its first step that is not
/// preparation (`cd`, `set -e`, `sleep`, …), without a redirected output.
pub fn command_summary(command: &str) -> String {
    let steps = steps(command);
    let step = steps
        .iter()
        .copied()
        .find(|step| !prepares(step))
        .or_else(|| steps.first().copied())
        .unwrap_or_default();
    // One line: a quoted script may span several.
    let words: Vec<&str> = without_redirect(step).split_whitespace().collect();
    words.join(" ").chars().take(SUMMARY_CHARS).collect()
}

/// The commands of a shell line or script, split at `;`, `&&`, `||` and line
/// ends outside quotes. Comments are left out.
fn steps(command: &str) -> Vec<&str> {
    let mut steps = Vec::new();
    let mut quote = None;
    let mut start = 0;
    let mut chars = command.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        match (quote, c) {
            (Some('\''), '\\') => {}
            (_, '\\') => {
                chars.next();
            }
            (Some(open), _) if open == c => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(c),
            (None, ';' | '\n') => {
                steps.push(&command[start..at]);
                start = at + 1;
            }
            (None, '&' | '|') if chars.peek().is_some_and(|(_, next)| *next == c) => {
                chars.next();
                steps.push(&command[start..at]);
                start = at + 2;
            }
            _ => {}
        }
    }
    steps.push(&command[start..]);
    steps
        .into_iter()
        .map(str::trim)
        .filter(|step| !step.is_empty() && !step.starts_with('#'))
        .collect()
}

fn prepares(step: &str) -> bool {
    matches!(
        step.split_whitespace().next(),
        Some("cd" | "set" | "sleep" | "export" | "source" | "." | "exit" | "true")
    )
}

/// `step` up to the redirections it ends with (`> log.txt 2>&1`).
fn without_redirect(step: &str) -> &str {
    let mut end = step.len();
    for (at, _) in step.rmatch_indices(" ") {
        let word = step[at + 1..end].trim();
        let target = step[..at].trim_end();
        if is_redirect(word) {
            end = at;
        } else if target
            .rsplit(' ')
            .next()
            .is_some_and(|op| matches!(op, ">" | ">>" | "2>" | "&>"))
        {
            // The file of an operator that stands on its own.
        } else {
            break;
        }
    }
    step[..end].trim_end()
}

fn is_redirect(word: &str) -> bool {
    let word = word.trim_start_matches(['1', '2', '&']);
    word.starts_with('>')
}

#[cfg(test)]
#[path = "tests/background_work.rs"]
mod tests;
