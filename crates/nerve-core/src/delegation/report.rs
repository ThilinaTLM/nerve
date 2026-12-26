//! The last response of a child, capped for the parent's context.

use super::HISTORY_WINDOW;
use crate::engine::Engine;
use crate::error::Result;
use crate::event::Event;
use crate::store::{self, events::HistoryPage};
use nerve_compat::number::format_byte_size;
use nerve_contracts::ConversationEventType;
use nerve_storage::db::rusqlite::Connection;
use std::fs;

const INLINE_BYTES: usize = 50 * 1024;

/// The newest events of the selected path, newest first.
pub(crate) fn recent(db: &Connection, id: &str) -> Result<Vec<Event>> {
    let page = HistoryPage {
        limit: Some(HISTORY_WINDOW),
        ..HistoryPage::default()
    };
    store::events::history_page(db, id, &page)
}

fn texts(event: &Event, separator: &str) -> String {
    event.payload["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"] == "text")
        .filter_map(|block| block["text"].as_str())
        .collect::<Vec<_>>()
        .join(separator)
}

/// The last assistant text of an execution that ended at `sequence`.
pub(crate) fn final_text(
    db: &Connection,
    id: &str,
    execution_id: &str,
    sequence: u64,
) -> Result<String> {
    for event in store::events::history_page(db, id, &HistoryPage::default())? {
        if event.id == execution_id {
            break;
        }
        if event.sequence > sequence || event.kind != ConversationEventType::AssistantMessage {
            continue;
        }
        let text = texts(&event, "\n");
        if !text.is_empty() {
            return Ok(text);
        }
    }
    Ok(String::new())
}

/// Only a completed execution ends with a report; otherwise the last message is often
/// mid-task narration and must not read as one.
pub(crate) fn last_message_label(finished: bool) -> &'static str {
    if finished {
        "Final response:"
    } else {
        "Last message:"
    }
}

impl Engine {
    /// The report as it goes into the parent's context. A long one is cut, with the full
    /// text in the child's report file.
    pub(crate) fn inline_report(
        &self,
        child_id: &str,
        execution_id: &str,
        report: &str,
    ) -> Result<String> {
        if report.len() <= INLINE_BYTES {
            return Ok(report.to_owned());
        }
        let directory = self
            .data_dir()
            .join("conversations")
            .join(child_id)
            .join("reports");
        let path = directory.join(format!("{execution_id}.md"));
        fs::create_dir_all(&directory)?;
        fs::write(&path, report)?;
        let mut end = INLINE_BYTES;
        while !report.is_char_boundary(end) {
            end -= 1;
        }
        let head = report[..end].trim_end_matches('\u{FFFD}');
        let omitted = report.len() - head.len();
        Ok(format!(
            "{head}\n[Showing the first {} of {}; {} omitted. Full response: {}]",
            format_byte_size(head.len() as u64),
            format_byte_size(report.len() as u64),
            format_byte_size(omitted as u64),
            path.display()
        ))
    }
}
