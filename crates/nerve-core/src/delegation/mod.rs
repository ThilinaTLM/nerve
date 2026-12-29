//! Sub-agents: full conversations their parent creates, prompts, asks about and stops. A
//! finished execution of a child becomes one notice for the parent.

mod report;
mod status;
mod tools;

pub(crate) use status::{duration, one_line};

use crate::error::Result;
use crate::inputs::Notice;
use crate::store;
use crate::unit::Unit;
use nerve_compat::text;
use nerve_contracts::{AsyncBash, AsyncBashStatus, ConversationEventType, SystemNotice};
use nerve_storage::db::rusqlite::Connection;
use serde_json::{Value, json};

/// Events looked at for a child's last response and assignment.
pub(crate) const HISTORY_WINDOW: i64 = 60;

/// Names compare without case and surrounding space.
pub(crate) fn name_key(name: &str) -> String {
    text::to_lower_case(text::trim(name))
}

/// The profile is read from the creating call: its arguments name it per assignment.
pub(crate) fn profile_of(
    db: &Connection,
    parent_id: &str,
    title: &str,
    tool_call_id: Option<&str>,
) -> Result<Option<String>> {
    let Some(tool_call_id) = tool_call_id else {
        return Ok(None);
    };
    let arguments = match store::tool_calls::get(db, tool_call_id)? {
        Some(open) if open.conversation_id == parent_id => Some(Value::Object(open.arguments)),
        _ => store::events::tool_response(db, parent_id, tool_call_id)?
            .map(|event| event.payload["arguments"].clone()),
    };
    let wanted = name_key(title);
    let assignment = arguments.as_ref().and_then(|arguments| {
        arguments["assignments"]
            .as_array()?
            .iter()
            .find(|item| name_key(item["name"].as_str().unwrap_or_default()) == wanted)
    });
    Ok(assignment
        .and_then(|item| item["profile"].as_str())
        .filter(|profile| !profile.is_empty())
        .map(str::to_owned))
}

pub(crate) fn running_commands(db: &Connection, conversation_id: &str) -> Result<Vec<AsyncBash>> {
    Ok(store::async_bash::list(db, conversation_id)?
        .into_iter()
        .filter(|row| row.status == AsyncBashStatus::Running)
        .collect())
}

impl Unit<'_> {
    /// Tells the parent of a sub-agent that one of its executions ended, in the job that
    /// ended it.
    pub(crate) fn execution_finished(
        &mut self,
        conversation_id: &str,
        execution_id: &str,
        transition: &str,
    ) -> Result<()> {
        let Some(child) = store::conversations::get(self.db, conversation_id)? else {
            return Ok(());
        };
        let Some(parent_id) = child.parent_conversation_id.clone() else {
            return Ok(());
        };
        // A stop from the lead pauses the lead first, and a notice would only grow its
        // next turn. `subagent_stop` reports the stop itself.
        if transition == "cancelled"
            && (self.engine.live().stopped_by_tool.contains(conversation_id)
                || store::conversations::require(self.db, &parent_id)?.paused)
        {
            return Ok(());
        }
        let profile = profile_of(
            self.db,
            &parent_id,
            &child.title,
            child.parent_tool_call_id.as_deref(),
        )?;
        let head = match profile {
            Some(profile) => format!("Sub-agent \"{}\" ({profile})", child.title),
            None => format!("Sub-agent \"{}\"", child.title),
        };
        // The terminal event is the one that was just appended.
        let sequence = store::events::last_sequence(self.db, conversation_id)?;
        let last = store::events::latest_execution(self.db, conversation_id)?;
        let response = report::final_text(self.db, conversation_id, execution_id, sequence)?;
        let body = if response.is_empty() {
            String::new()
        } else {
            let report = self
                .engine
                .inline_report(conversation_id, execution_id, &response)?;
            if transition == "completed" {
                format!("\n{report}")
            } else {
                format!("\n{}\n{report}", report::last_message_label(false))
            }
        };
        let background = running_commands(self.db, conversation_id)?;
        let first = match transition {
            "cancelled" => format!("{head} was stopped by the user."),
            "failed" => {
                let failure = last
                    .as_ref()
                    .and_then(|event| event.payload["failure"]["message"].as_str());
                format!("{head} failed: {}", failure.unwrap_or("unknown error"))
            }
            "interrupted" => format!("{head} interrupted."),
            _ if !background.is_empty() => {
                let mut lines = vec![format!(
                    "{head} is waiting on {} and accepts follow-ups:",
                    status::background_label(background.len())
                )];
                lines.extend(status::background_lines(&background, self.engine.now_ms()));
                lines.join("\n")
            }
            _ => format!("{head} completed."),
        };
        // The assignment this execution worked on: its first parent-sourced message.
        let mut assignment = execution_id.to_owned();
        for event in report::recent(self.db, conversation_id)? {
            if event.id == execution_id {
                break;
            }
            if event.sequence < sequence
                && event.kind == ConversationEventType::UserMessage
                && event.text("source") == Some("parent_conversation")
                && let Some(input_id) = &event.input_id
            {
                assignment.clone_from(input_id);
            }
        }
        let content: SystemNotice = serde_json::from_value(json!({
            "subtype": "task_result",
            "producer": conversation_id,
            "task": { "kind": "subagent", "id": conversation_id, "assignmentId": assignment },
            "outcome": transition,
            "text": format!("{first}{body}"),
            "assetIds": [],
        }))?;
        self.enqueue_notice(Notice {
            conversation_id: parent_id,
            input_id: format!("input_{execution_id}"),
            content,
            wake_when_idle: true,
        })
    }
}
