//! References found in committed history: in the user's prompts and in what commands of the
//! agent created.

mod github;

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;

use nerve_compat::json::WholeNumber as _;
use crate::engine::Engine;
use crate::error::Result;
use crate::event::Event;
use crate::store;
use crate::unit::Unit;
use github::{Source, created_references, parse_remote, prompt_references};
use nerve_contracts::{
    Conversation, ConversationEventType, ConversationReference,
    ConversationReferenceRelationship as Relationship,
};
use regex::Regex;
use std::sync::LazyLock;

static MENTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)#[0-9]|/(?:pull|issues)/").expect("a valid pattern"));
static CREATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)(?-u:\b)gh(?-u:\b).*(?-u:\b)(?:pr|issue)(?-u:\b).*(?-u:\b)create(?-u:\b)")
        .expect("a valid pattern")
});

/// What an event may hold.
enum Candidate {
    Prompt(String),
    Tool {
        python: bool,
        text: String,
        exit_code: Option<i64>,
        output: String,
    },
    /// A completed background command; its command is read from the row.
    Bash {
        id: String,
        exit_code: Option<i64>,
        report: String,
    },
}

fn candidate(event: &Event, child: bool) -> Option<Candidate> {
    let payload = &event.payload;
    match event.kind {
        ConversationEventType::UserMessage if event.text("source") == Some("user") && !child => {
            let text = event.text("originalText")?;
            MENTION
                .is_match(text)
                .then(|| Candidate::Prompt(text.to_owned()))
        }
        ConversationEventType::ToolCallResponse if event.text("outcome") == Some("completed") => {
            let name = event.text("toolName")?;
            let python = match name.strip_prefix("functions.").unwrap_or(name) {
                "bash" => false,
                "python_exec" => true,
                _ => return None,
            };
            // Scripts run from a path have no code to inspect.
            let key = if python { "code" } else { "command" };
            let text = payload["arguments"][key].as_str()?;
            if !CREATION.is_match(text) {
                return None;
            }
            let preview = &payload["userProjection"]["resultPreview"];
            let exit_code = preview["details"]["exitCode"]
                .whole_i64()
                .or_else(|| preview["exitCode"].whole_i64());
            // The full text for the agent; the user preview may hide lines.
            let output: Vec<&str> = payload["agentProjection"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|block| block["type"] == "text")
                .filter_map(|block| block["text"].as_str())
                .collect();
            Some(Candidate::Tool {
                python,
                text: text.to_owned(),
                exit_code,
                output: output.join("\n"),
            })
        }
        ConversationEventType::SystemEvent
            if event.text("subtype") == Some("task_result")
                && payload["task"]["kind"] == "bash"
                && event.text("outcome") == Some("completed") =>
        {
            Some(Candidate::Bash {
                id: payload["task"]["id"].as_str()?.to_owned(),
                exit_code: payload["task"]["exitCode"].whole_i64(),
                report: event.text("text").unwrap_or_default().to_owned(),
            })
        }
        _ => None,
    }
}

impl Unit<'_> {
    /// Looks for references once the event is committed; discovering remotes takes time.
    pub(crate) fn extract_references(&mut self, event: &Event) {
        let Ok(Some(conversation)) = store::conversations::get(self.db, &event.conversation_id)
        else {
            return;
        };
        let child = conversation.parent_conversation_id.is_some();
        let Some(mut found) = candidate(event, child) else {
            return;
        };
        if let Candidate::Bash {
            id,
            exit_code,
            report,
        } = &found
        {
            let command = store::async_bash::get(self.db, id)
                .ok()
                .flatten()
                .map(|row| row.command)
                .unwrap_or_default();
            if !CREATION.is_match(&command) {
                return;
            }
            let output = report
                .strip_prefix(&format!("{command}\n"))
                .unwrap_or_default()
                .to_owned();
            found = Candidate::Tool {
                python: false,
                exit_code: *exit_code,
                text: command,
                output,
            };
        }
        let event_id = event.id.clone();
        let created_at = event.created_at.clone();
        self.after(move |engine| {
            let engine = engine.clone();
            engine.clone().spawn(async move {
                let id = conversation.id.clone();
                if let Err(error) = engine
                    .store_references(conversation, found, event_id, created_at)
                    .await
                {
                    engine.report_failure(&id, "references.extract", &error);
                }
            });
        });
    }
}

impl Engine {
    async fn store_references(
        &self,
        conversation: Conversation,
        found: Candidate,
        event_id: String,
        created_at: String,
    ) -> Result<()> {
        let remotes: Vec<_> = self
            .ports()
            .git_remotes
            .remotes(&conversation.project_id)
            .await
            .iter()
            .filter_map(|url| parse_remote(url))
            .collect();
        let references = match &found {
            Candidate::Prompt(text) => prompt_references(text, &remotes),
            Candidate::Tool {
                python,
                text,
                exit_code,
                output,
            } => {
                let source = if *python {
                    Source::Python(text)
                } else {
                    Source::Shell(text)
                };
                created_references(source, *exit_code, output, &remotes)
            }
            Candidate::Bash { .. } => Vec::new(),
        };
        if references.is_empty() {
            return Ok(());
        }
        self.unit(move |unit| {
            unit.add_references(&conversation.id, &references, &event_id, &created_at)
        })
        .await
    }
}

impl Unit<'_> {
    /// What a sub-agent creates also belongs to its lead.
    fn add_references(
        &mut self,
        conversation_id: &str,
        references: &[ConversationReference],
        event_id: &str,
        created_at: &str,
    ) -> Result<()> {
        // The conversation may have been deleted while remotes were discovered.
        if store::conversations::raw_identity(self.db, conversation_id)?.is_none() {
            return Ok(());
        }
        let mut root = conversation_id.to_owned();
        while let Some(parent) = store::conversations::parent_id(self.db, &root)? {
            root = parent;
        }
        let mut changed = Vec::new();
        for reference in references {
            let mut targets = vec![conversation_id];
            if reference.relationship == Relationship::Created && root != conversation_id {
                targets.push(&root);
            }
            for target in targets {
                if store::references::upsert(self.db, target, reference, event_id, created_at)?
                    && !changed.iter().any(|id| id == target)
                {
                    changed.push(target.to_owned());
                }
            }
        }
        for id in changed {
            self.publish_summary(&id);
        }
        Ok(())
    }
}
