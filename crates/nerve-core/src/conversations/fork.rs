//! A fork is a new idle top-level conversation holding the source's history up to an event.

use crate::change::Change;
use crate::engine::Engine;
use crate::error::{Error, Result};
use crate::event::Event;
use crate::store;
use nerve_contracts::{
    Asset, Conversation, ConversationEventType, ConversationSnapshot, ConversationStatus,
    LlmRepresentation,
};
use regex::{Captures, Regex};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

static CHILD_REPORT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"conversations/([A-Za-z0-9_-]+)/reports/([A-Za-z0-9_-]+\.md)")
        .expect("the report pattern is valid")
});
static FORK_PREFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^F([0-9]+): ").expect("the fork pattern is valid"));

/// `Title` → `F1: Title`: the smallest free fork number among the titles. Forking a fork
/// numbers from the same base.
pub(crate) fn fork_title(title: &str, existing: &[String]) -> String {
    let base = FORK_PREFIX.replace(title, "");
    let taken: HashSet<u64> = existing
        .iter()
        .filter_map(|other| {
            let found = FORK_PREFIX.captures(other)?;
            (other[found[0].len()..] == *base)
                .then(|| found[1].parse().ok())
                .flatten()
        })
        .collect();
    let mut next = 1;
    while taken.contains(&next) {
        next += 1;
    }
    format!("F{next}: {base}")
}

struct Rewrite<'a> {
    ids: &'a HashMap<String, String>,
    source_id: &'a str,
    fork_id: &'a str,
    /// Sub-agent reports to copy, as `{child}/{file}`.
    reports: BTreeSet<String>,
}

impl Rewrite<'_> {
    /// Replaces copied ids and managed paths anywhere in a payload.
    fn value(&mut self, value: &mut Value) {
        match value {
            Value::String(text) => {
                if let Some(mapped) = self.ids.get(text.as_str()) {
                    text.clone_from(mapped);
                } else if text.contains("conversations/") {
                    let moved = CHILD_REPORT.replace_all(text, |found: &Captures<'_>| {
                        // The source's own reports are covered by the prefix below.
                        if found[1] == *self.source_id {
                            return found[0].to_owned();
                        }
                        self.reports.insert(format!("{}/{}", &found[1], &found[2]));
                        format!("conversations/{}/reports/{}", self.fork_id, &found[2])
                    });
                    *text = moved.replace(
                        &format!("conversations/{}/", self.source_id),
                        &format!("conversations/{}/", self.fork_id),
                    );
                }
            }
            Value::Array(items) => items.iter_mut().for_each(|item| self.value(item)),
            Value::Object(members) => members.values_mut().for_each(|item| self.value(item)),
            _ => {}
        }
    }
}

/// The missing folders above `target`, readable by the user only.
fn private_parent(target: &Path) -> std::io::Result<()> {
    match target.parent() {
        Some(parent) => nerve_storage::files::ensure_private_dir(parent),
        None => Ok(()),
    }
}

/// Copies a file or folder; existing files stay, a missing source is nothing. A link
/// is copied as a link: following it would copy what it points at, or recurse forever.
fn copy(source: &Path, target: &Path) -> std::io::Result<()> {
    let info = match fs::symlink_metadata(source) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        info => info?,
    };
    if info.is_symlink() {
        if fs::symlink_metadata(target).is_err() {
            private_parent(target)?;
            // Absolute, as Node's `cp` writes it.
            let linked = fs::read_link(source)?;
            let linked = source
                .parent()
                .map_or(linked.clone(), |dir| dir.join(&linked));
            link(&linked, target)?;
        }
    } else if info.is_dir() {
        // Like Node's `cp`, a folder it creates gets the mode of its source.
        if !target.exists() {
            fs::create_dir_all(target)?;
            fs::set_permissions(target, info.permissions())?;
        }
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            copy(&entry.path(), &target.join(entry.file_name()))?;
        }
    } else if !target.exists() {
        private_parent(target)?;
        fs::copy(source, target)?;
    }
    Ok(())
}

#[cfg(unix)]
fn link(original: &Path, at: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(original, at)
}

#[cfg(windows)]
fn link(original: &Path, at: &Path) -> std::io::Result<()> {
    if original.is_dir() {
        std::os::windows::fs::symlink_dir(original, at)
    } else {
        std::os::windows::fs::symlink_file(original, at)
    }
}

struct Plan {
    source: Conversation,
    working_directory: String,
    path: Vec<Event>,
    assets: Vec<Asset>,
}

impl Engine {
    pub async fn fork(&self, source_id: &str, event_id: &str) -> Result<ConversationSnapshot> {
        let source = source_id.to_owned();
        let event = event_id.to_owned();
        let plan = self
            .unit(move |unit| {
                unit.assert_quiescent(&source)?;
                let missing = || Error::not_found("Conversation not found");
                let row = store::conversations::get(unit.db, &source)?.ok_or_else(missing)?;
                let context =
                    store::conversations::context(unit.db, &source)?.ok_or_else(missing)?;
                if row.parent_conversation_id.is_some() {
                    return Err(Error::conflict("Sub-agent conversations cannot be forked"));
                }
                if store::events::get(unit.db, &event)?
                    .is_none_or(|found| found.conversation_id != source)
                {
                    return Err(Error::conflict(
                        "Fork event belongs to another conversation",
                    ));
                }
                Ok(Plan {
                    source: row,
                    working_directory: context.working_directory,
                    path: store::events::path_to(unit.db, &source, &event)?,
                    assets: store::assets::list(unit.db, &source)?,
                })
            })
            .await?;
        let fork_id = self.new_id("conv");
        let directory = self.asset_path(&format!("conversations/{fork_id}"))?;
        let forked = self.write_fork(&fork_id, plan).await;
        if let Err(error) = forked {
            let _ = self
                .blocking(move || Ok(fs::remove_dir_all(directory)?))
                .await;
            return Err(error);
        }
        self.snapshot(&fork_id).await
    }

    async fn write_fork(&self, fork_id: &str, plan: Plan) -> Result<()> {
        let source_id = plan.source.id.clone();
        let mut event_ids = HashMap::new();
        for event in &plan.path {
            event_ids.insert(event.id.clone(), self.new_id("evt"));
        }
        let copied: Vec<Asset> = plan
            .assets
            .into_iter()
            .filter(|asset| {
                asset
                    .event_id
                    .as_ref()
                    .is_some_and(|event| event_ids.contains_key(event))
            })
            .collect();
        let mut ids = event_ids.clone();
        let mut asset_ids = HashMap::new();
        for asset in &copied {
            let id = self.new_id("asset");
            asset_ids.insert(asset.id.clone(), id.clone());
            ids.insert(asset.id.clone(), id);
        }
        let mut rewrite = Rewrite {
            ids: &ids,
            source_id: &source_id,
            fork_id,
            reports: BTreeSet::new(),
        };
        let mut events = Vec::with_capacity(plan.path.len() + 2);
        for (index, event) in plan.path.iter().enumerate() {
            let mut payload = event.payload.clone();
            rewrite.value(&mut payload);
            events.push(Event {
                id: event_ids[&event.id].clone(),
                conversation_id: fork_id.to_owned(),
                sequence: index as u64 + 1,
                previous_event_id: event
                    .previous_event_id
                    .as_ref()
                    .and_then(|previous| event_ids.get(previous).cloned()),
                input_id: None,
                payload,
                ..event.clone()
            });
        }
        let reports = rewrite.reports;
        let source_prefix = format!("conversations/{source_id}/");
        let fork_prefix = format!("conversations/{fork_id}/");
        let assets: Vec<Asset> = copied
            .into_iter()
            .map(|asset| Asset {
                id: asset_ids[&asset.id].clone(),
                conversation_id: fork_id.to_owned(),
                event_id: asset
                    .event_id
                    .as_ref()
                    .and_then(|event| event_ids.get(event).cloned()),
                async_bash_id: None,
                logical_path: match asset.logical_path.strip_prefix(&source_prefix) {
                    Some(rest) => format!("{fork_prefix}{rest}"),
                    None => asset.logical_path.clone(),
                },
                ..asset
            })
            .collect();

        self.copy_fork_files(&source_id, fork_id, &plan.path, &assets, reports)
            .await?;
        self.ports()
            .configuration
            .copy_conversation_configuration(&source_id, fork_id)
            .await?;

        // Sub-agents the model addressed before the fork point.
        let delegated: HashSet<String> = plan
            .path
            .iter()
            .filter(|event| {
                event.kind == ConversationEventType::ToolCallResponse
                    && event.text("toolName") == Some("subagent_prompt")
            })
            .filter_map(|event| event.text("toolCallId").map(str::to_owned))
            .collect();

        // The rest is one job: the title number and the rows land in one step.
        let fork_id = fork_id.to_owned();
        let source = plan.source;
        let engine = self.clone();
        let working_directory = plan.working_directory;
        self.unit(move |unit| {
            let now = engine.now();
            let mut children = store::conversations::list(
                unit.db,
                &source.project_id,
                Some(&source.id),
            )?
            .0;
            children.retain(|child| {
                child
                    .parent_tool_call_id
                    .as_ref()
                    .is_some_and(|call| delegated.contains(call))
            });
            children.sort_by(|a, b| a.created_at.cmp(&b.created_at));
            let mut agents: Vec<String> = Vec::new();
            for child in children {
                if !agents.contains(&child.title) {
                    agents.push(child.title);
                }
            }
            let new_event = |sequence: usize, previous: Option<String>, llm, payload| Event {
                id: engine.new_id("evt"),
                conversation_id: fork_id.clone(),
                sequence: sequence as u64,
                previous_event_id: previous,
                kind: ConversationEventType::SystemEvent,
                llm_representation: llm,
                turn_id: None,
                input_id: None,
                payload,
                created_at: now.clone(),
            };
            // A path that ends inside an execution is closed, or the fork would look
            // unfinished: the event that completed it lies after the fork point.
            let open = events
                .iter()
                .rev()
                .find_map(Event::execution_state)
                .filter(|(transition, _)| {
                    matches!(*transition, "started" | "retrying" | "waiting")
                })
                .map(|(_, execution)| execution.to_owned());
            if let Some(execution) = open {
                let closing = new_event(
                    events.len() + 1,
                    events.last().map(|event| event.id.clone()),
                    LlmRepresentation::None,
                    json!({
                        "subtype": "execution_state",
                        "transition": "completed",
                        "executionId": execution,
                    }),
                );
                events.push(closing);
            }
            let mut text = format!("Forked from conversation {}.", source.id);
            if !agents.is_empty() {
                text.push_str(&format!(
                    " Sub-agents from before this point ({}) are not available in this conversation. Using one of those names starts a new agent without its earlier context.",
                    agents.join(", ")
                ));
            }
            let notice = new_event(
                events.len() + 1,
                events.last().map(|event| event.id.clone()),
                LlmRepresentation::User,
                json!({
                    "subtype": "fork",
                    "sourceConversationId": source.id,
                    "sourceTitle": source.title,
                    "subagents": agents,
                    "text": text,
                }),
            );
            let titles = store::conversations::titles(unit.db, &source.project_id)?;
            let conversation = Conversation {
                id: fork_id.clone(),
                project_id: source.project_id.clone(),
                parent_conversation_id: None,
                parent_tool_call_id: None,
                head_event_id: Some(notice.id.clone()),
                title: fork_title(&source.title, &titles),
                status: ConversationStatus::Idle,
                status_event_sequence: notice.sequence,
                status_cleared_at: None,
                paused: false,
                next_input_sequence: 1,
                pinned_at: None,
                completed_at: None,
                // Recency falls back to creation, so the fork lists above its source.
                last_user_message_at: None,
                created_at: now.clone(),
                updated_at: now.clone(),
            };
            store::conversations::insert(unit.db, &conversation, &working_directory)?;
            events.push(notice);
            for event in &events {
                store::events::insert(unit.db, event)?;
            }
            for asset in &assets {
                store::assets::insert(unit.db, asset)?;
            }
            store::references::copy(unit.db, &source.id, &fork_id, &event_ids)?;
            unit.publish_summary(&fork_id);
            let mut config = engine.history_config(&fork_id, working_directory);
            let summary = engine.ports().configuration.summary(&fork_id);
            config.model = summary.model;
            config.reasoning_level = summary.reasoning_level;
            config.permission_rule_set_id = summary.permission_rule_set_id;
            config.agent_profile = summary.agent_profile;
            unit.publish(Change::ConfigChanged {
                conversation_id: fork_id,
                config: Box::new(config),
            });
            Ok(())
        })
        .await
    }

    async fn copy_fork_files(
        &self,
        source_id: &str,
        fork_id: &str,
        path: &[Event],
        assets: &[Asset],
        reports: BTreeSet<String>,
    ) -> Result<()> {
        let mut entries: BTreeSet<String> =
            ["reports".to_owned(), "quick-script".to_owned()].into();
        for event in path {
            if event.kind == ConversationEventType::ToolCallResponse
                && let Some(call) = event.text("toolCallId")
            {
                entries.insert(format!("tool-calls/{call}"));
            }
        }
        let fork_prefix = format!("conversations/{fork_id}/");
        for asset in assets {
            let Some(rest) = asset.logical_path.strip_prefix(&fork_prefix) else {
                continue;
            };
            let parts: Vec<&str> = rest.split('/').collect();
            if parts.iter().any(|part| matches!(*part, "" | "." | "..")) {
                continue;
            }
            // Owner folders are copied whole.
            entries.insert(parts[..parts.len().min(2)].join("/"));
        }
        let root = self.asset_path("conversations")?;
        let from = root.join(source_id);
        let to = root.join(fork_id);
        self.blocking(move || {
            fs::create_dir_all(&to)?;
            nerve_storage::files::set_mode(&to, 0o700)?;
            for entry in entries {
                let (source, target) = (from.join(&entry), to.join(&entry));
                if source.exists() {
                    private_parent(&target)?;
                }
                copy(&source, &target)?;
            }
            // Sub-agent reports go last: they land in the folder copied with `reports`.
            for report in reports {
                if let Some((child, file)) = report.split_once('/') {
                    copy(
                        &root.join(child).join("reports").join(file),
                        &to.join("reports").join(file),
                    )?;
                }
            }
            Ok(())
        })
        .await
    }
}

#[cfg(test)]
#[path = "tests/fork.rs"]
mod tests;
