//! Changing and deleting conversations and projects, and the reads clients page through.

use crate::change::Change;
use crate::context::{ProjectionOptions, clearing_policy, estimate_path_usage};
use crate::engine::Engine;
use crate::error::{Error, ErrorKind, Result};
use crate::event::Event;
use crate::ports::{ContextPatch, ConversationRef, PreviewInput, ProfileApply};
use crate::store::{self, events::HistoryPage};
use crate::unit::Unit;
use nerve_compat::json::WholeNumber as _;
use nerve_contracts::{
    ContextUsage, ConversationGetUsageResult, ConversationHistoryConfig,
    ConversationSetAgentProfileResult, ConversationSummary, ConversationUpdateParamsPatch,
    EventTreeNode, LeadSettingsOverrides, ProfileTarget, Project,
};
use serde_json::{Map, Value};

/// `conversation.configure`: absent fields stay.
#[derive(Debug, Clone, Default)]
pub struct Configure {
    pub context: ContextPatch,
    pub working_directory: Option<String>,
}

/// What a system prompt preview is for.
#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)] // Built once per request and matched at once.
pub enum PreviewTarget {
    Saved(String),
    /// A conversation that does not exist yet.
    New {
        project_id: String,
        context: ContextPatch,
        working_directory: Option<String>,
        overrides: Option<LeadSettingsOverrides>,
        agent_profile: Option<ProfileTarget>,
    },
}

impl Unit<'_> {
    /// Refuses history changes while something works on the conversation.
    pub(crate) fn assert_quiescent(&mut self, id: &str) -> Result<()> {
        if store::conversations::get(self.db, id)?.is_none() {
            return Err(Error::not_found(format!("Conversation not found: {id}")));
        }
        self.engine.assert_compaction_idle(id)?;
        if self.engine.is_executing(id) || store::tool_calls::count(self.db, id)? != 0 {
            return Err(Error::conflict(
                "Conversation has unfinished execution or tool calls",
            ));
        }
        Ok(())
    }

    pub(crate) fn update_conversation(
        &mut self,
        id: &str,
        patch: &ConversationUpdateParamsPatch,
    ) -> Result<()> {
        let now = self.engine.now();
        if patch.title.is_some() {
            self.engine.forget_title(id);
        }
        store::conversations::modify(self.db, id, |conversation| {
            if let Some(title) = &patch.title {
                conversation.title = title.clone();
            }
            if let Some(pinned) = patch.pinned {
                conversation.pinned_at = pinned.then(|| now.clone());
            }
            if let Some(completed) = patch.completed {
                conversation.completed_at = completed.then(|| now.clone());
            }
            if patch.clear_status == Some(true) {
                conversation.status_cleared_at = Some(now.clone());
            }
            conversation.updated_at = now.clone();
        })?;
        self.refresh(id, false);
        self.publish_summary(id);
        Ok(())
    }
}

impl Engine {
    pub async fn update_conversation(
        &self,
        id: &str,
        patch: ConversationUpdateParamsPatch,
    ) -> Result<()> {
        let id = id.to_owned();
        self.unit(move |unit| unit.update_conversation(&id, &patch))
            .await
    }

    pub async fn configure(&self, id: &str, patch: Configure) -> Result<ConversationHistoryConfig> {
        let key = id.to_owned();
        self.read_db(move |db| store::conversations::context(db, &key))
            .await?
            .ok_or_else(|| Error::not_found("Conversation not found"))?;
        if patch.context != ContextPatch::default() {
            self.ports()
                .configuration
                .configure_context(id, &patch.context)
                .await?;
        }
        let id = id.to_owned();
        let engine = self.clone();
        self.unit(move |unit| {
            if let Some(directory) = &patch.working_directory {
                store::conversations::set_working_directory(unit.db, &id, directory)?;
            }
            let context = store::conversations::context(unit.db, &id)?
                .ok_or_else(|| Error::not_found("Conversation not found"))?;
            let config = engine.history_config(&id, context.working_directory);
            unit.publish(Change::ConfigChanged {
                conversation_id: id.clone(),
                config: Box::new(config.clone()),
            });
            unit.publish_summary(&id);
            Ok(config)
        })
        .await
    }

    /// Selects the branch that new events continue.
    pub async fn select_head(&self, id: &str, event_id: Option<String>) -> Result<()> {
        let id = id.to_owned();
        let now = self.now();
        self.unit(move |unit| {
            unit.assert_quiescent(&id)?;
            if let Some(event_id) = &event_id
                && store::events::get(unit.db, event_id)?
                    .is_none_or(|event| event.conversation_id != id)
            {
                return Err(Error::conflict(
                    "Head event belongs to another conversation",
                ));
            }
            store::conversations::modify(unit.db, &id, |conversation| {
                conversation.head_event_id = event_id.clone();
                conversation.updated_at = now;
            })?;
            unit.emit(Change::HeadChanged {
                conversation_id: id,
                head_event_id: event_id,
            })
        })
        .await
    }

    /// Deletes the conversation with all descendants and their files. Damaged history
    /// does not prevent it.
    pub async fn delete_conversation(&self, id: &str) -> Result<()> {
        let key = id.to_owned();
        let found = self
            .read_db(move |db| {
                let Some(identity) = store::conversations::raw_identity(db, &key)? else {
                    return Ok(None);
                };
                let mut ids = vec![key.clone()];
                for descendant in store::conversations::descendant_ids(db, &key)? {
                    if !ids.contains(&descendant) {
                        ids.push(descendant);
                    }
                }
                Ok(Some((identity.parent_conversation_id, ids)))
            })
            .await?;
        let Some((parent, ids)) = found else {
            return Ok(());
        };
        let root = id.to_owned();
        let remove = {
            let ids = ids.clone();
            async move {
                self.delete_conversation_files(&ids).await?;
                self.unit(move |unit| store::conversations::delete(unit.db, &root))
                    .await
            }
        };
        self.discard(&ids, remove).await?;
        self.ports().models.cleanup_sessions(&ids).await;
        self.ports().effects.conversations_deleted(&ids).await;
        self.unit(move |unit| {
            for id in &ids {
                unit.engine.forget_title(id);
                unit.engine.delete_compaction(id);
                unit.emit(Change::ConversationDeleted {
                    conversation_id: id.clone(),
                })?;
            }
            if let Some(parent) = parent {
                unit.publish_summary(&parent);
            }
            Ok(())
        })
        .await
    }

    pub async fn update_project(
        &self,
        id: &str,
        name: Option<String>,
        directory: Option<String>,
    ) -> Result<Project> {
        let id = id.to_owned();
        let now = self.now();
        self.unit(move |unit| {
            let mut project = store::projects::get(unit.db, &id)?
                .ok_or_else(|| Error::not_found(format!("Project not found: {id}")))?;
            project.name = name.unwrap_or(project.name);
            project.directory = directory.unwrap_or(project.directory);
            project.updated_at = now;
            store::projects::update(unit.db, &project)?;
            Ok(project)
        })
        .await
    }

    pub async fn delete_project(&self, id: &str) -> Result<()> {
        let key = id.to_owned();
        let roots = self
            .read_db(move |db| {
                Ok(store::conversations::identities(db)?
                    .into_iter()
                    .filter(|(_, parent)| parent.is_none())
                    .map(|(conversation, _)| conversation)
                    .collect::<Vec<_>>())
            })
            .await?;
        for root in roots {
            let check = root.clone();
            let owner = self
                .read_db(move |db| store::conversations::raw_identity(db, &check))
                .await?;
            if owner.is_some_and(|identity| identity.project_id == key) {
                self.delete_conversation(&root).await?;
            }
        }
        let key = id.to_owned();
        self.unit(move |unit| {
            unit.db
                .execute("DELETE FROM project WHERE id = ?", [&key])?;
            Ok(())
        })
        .await?;
        self.ports().project_cleanup.project_deleted(id).await;
        Ok(())
    }

    /// Rows that do not parse are reported and skipped.
    pub async fn list_conversations(
        &self,
        project_id: &str,
        parent: Option<&str>,
    ) -> Result<Vec<ConversationSummary>> {
        let project_id = project_id.to_owned();
        let parent = parent.map(str::to_owned);
        let (summaries, failures) = self
            .read_db(move |db| store::conversations::list(db, &project_id, parent.as_deref()))
            .await?;
        for (id, message) in failures {
            self.report_failure(&id, "list", &Error::internal(message));
        }
        Ok(summaries)
    }

    pub async fn usage(&self, id: &str) -> Result<ConversationGetUsageResult> {
        let key = id.to_owned();
        let mut usage = self
            .read_db(move |db| store::events::usage(db, &key))
            .await?;
        // A run changes the answer with every step.
        if !self.is_executing(id) {
            usage.compactable = self.compactable(id).await;
        }
        Ok(usage)
    }

    /// A page of the selected path for a client, newest first.
    pub async fn history_page(&self, id: &str, page: HistoryPage) -> Result<Vec<Event>> {
        let key = id.to_owned();
        let read = self
            .read_db(move |db| store::events::history_rows(db, &key, &page))
            .await
            .and_then(store::events::transferred);
        self.reported_read(id, read)
    }

    pub async fn events_since(&self, id: &str, sequence: u64) -> Result<Vec<Event>> {
        let key = id.to_owned();
        let read = self
            .read_db(move |db| store::events::since_rows(db, &key, sequence))
            .await
            .and_then(store::events::transferred);
        self.reported_read(id, read)
    }

    /// Rows that no longer decode raise the conversation's activity.
    fn reported_read<T>(&self, id: &str, read: Result<T>) -> Result<T> {
        if let Err(error) = &read
            && error.kind == ErrorKind::Internal
        {
            self.report_failure(id, "events.read", error);
        }
        read
    }

    pub async fn tree(&self, id: &str) -> Result<Vec<EventTreeNode>> {
        let id = id.to_owned();
        self.read_db(move |db| store::events::tree_nodes(db, &id))
            .await
    }

    /// The agent projection and the stored result of a settled call.
    pub async fn tool_call_details(
        &self,
        conversation_id: &str,
        tool_call_id: &str,
    ) -> Result<(Value, Value)> {
        let conversation = conversation_id.to_owned();
        let call = tool_call_id.to_owned();
        let (event, assets) = self
            .read_db(move |db| {
                let event = store::events::tool_response(db, &conversation, &call)?;
                Ok((event, store::assets::list(db, &conversation)?))
            })
            .await?;
        let event = event
            .ok_or_else(|| Error::not_found("Tool call response not found in conversation"))?;
        let missing = || Error::not_found("Asset not found.");
        let owned = |id: Option<&str>| id == Some(tool_call_id);
        let payload = assets
            .iter()
            .find(|asset| {
                owned(asset.tool_call_id.as_deref()) && asset.logical_path.ends_with("/result.json")
            })
            .ok_or_else(missing)?;
        let bytes = self.read_asset(&payload.id).await?;
        let mut result =
            nerve_compat::json::parse(&String::from_utf8_lossy(&bytes)).map_err(Error::from)?;
        if let Some(blocks) = result
            .get_mut("contentBlocks")
            .and_then(Value::as_array_mut)
        {
            for block in blocks {
                if block["type"] != "image" {
                    continue;
                }
                let image = assets
                    .iter()
                    .find(|asset| Some(asset.id.as_str()) == block["assetId"].as_str())
                    .ok_or_else(missing)?;
                if !owned(image.tool_call_id.as_deref()) {
                    return Err(Error::conflict("Image asset does not belong to tool call"));
                }
                block["byteLength"] = image.byte_length.into();
            }
        }
        Ok((event.payload["agentProjection"].clone(), result))
    }

    /// Arguments of a model tool call: the open row, or its recorded response.
    pub async fn tool_call_arguments(
        &self,
        conversation_id: &str,
        tool_call_id: &str,
    ) -> Result<Option<Map<String, Value>>> {
        let conversation = conversation_id.to_owned();
        let call = tool_call_id.to_owned();
        self.read_db(move |db| {
            if let Some(open) = store::tool_calls::get(db, &call)?
                && open.conversation_id == conversation
            {
                return Ok(Some(open.arguments));
            }
            Ok(store::events::tool_response(db, &conversation, &call)?
                .and_then(|event| event.payload["arguments"].as_object().cloned()))
        })
        .await
    }

    /// The configuration's preview of the next request's system prompt; runs no model.
    pub async fn preview_system_prompt(&self, target: PreviewTarget) -> Result<Value> {
        let (conversation, context, overrides, agent_profile, saved) = match target {
            PreviewTarget::Saved(id) => {
                let key = id.clone();
                let found = self
                    .read_db(move |db| {
                        Ok(store::conversations::get(db, &key)?
                            .zip(store::conversations::context(db, &key)?))
                    })
                    .await?;
                let (row, context) =
                    found.ok_or_else(|| Error::not_found("Conversation not found"))?;
                (
                    ConversationRef {
                        id: Some(id),
                        project_id: row.project_id,
                        parent_conversation_id: row.parent_conversation_id,
                    },
                    ContextPatch::default(),
                    None,
                    None,
                    Some(context.working_directory),
                )
            }
            PreviewTarget::New {
                project_id,
                context,
                working_directory,
                overrides,
                agent_profile,
            } => (
                ConversationRef {
                    id: None,
                    project_id,
                    parent_conversation_id: None,
                },
                ContextPatch {
                    system_prompt: Some(context.system_prompt.flatten()),
                    instructions: Some(context.instructions.flatten()),
                },
                overrides,
                agent_profile,
                working_directory,
            ),
        };
        let key = conversation.project_id.clone();
        let project = self
            .read_db(move |db| store::projects::get(db, &key))
            .await?
            .ok_or_else(|| Error::not_found("Project not found"))?;
        let input = PreviewInput {
            conversation,
            working_directory: saved.unwrap_or_else(|| project.directory.clone()),
            context,
            project_dir: project.directory,
            core_tools: self.core_tool_specs(),
            overrides,
            agent_profile,
        };
        Ok(self.ports().configuration.capture_preview(input).await?)
    }

    /// Republishes a conversation, and its ancestors, when the agent settings its row
    /// shows changed. An unknown conversation publishes nothing.
    pub async fn publish_agent_summary(&self, id: &str) -> Result<()> {
        let id = id.to_owned();
        self.unit(move |unit| {
            unit.publish_summary(&id);
            Ok(())
        })
        .await
    }

    pub async fn context_usage(&self, id: &str) -> Result<ContextUsage> {
        let key = id.to_owned();
        let path = self
            .read_db(move |db| store::events::path(db, &key))
            .await?;
        let ports = self.ports();
        let capture = ports.configuration.capture_compaction(id).await.ok();
        let mut options = ProjectionOptions::default();
        self.load_projection(&path, &mut options).await?;
        options.clearing = capture
            .as_ref()
            .and_then(|capture| clearing_policy(capture.tool_output_clearing));
        let tokens = estimate_path_usage(&path, &options)?;
        let window = match &capture {
            Some(capture) => match ports.models.resolve(&capture.model).await {
                Ok(resolved) => resolved.model["contextWindow"].whole_u64().unwrap_or(0),
                Err(_) => 0,
            },
            None => 0,
        };
        Ok(ContextUsage {
            tokens: Some(tokens),
            context_window: window,
            percent: (window > 0).then(|| (tokens as f64 / window as f64 * 100.0).round()),
        })
    }

    /// `conversation.setAgentProfile`.
    pub async fn set_agent_profile(
        &self,
        conversation_id: &str,
        confirmation: Value,
    ) -> Result<ConversationSetAgentProfileResult> {
        if self.is_creating(conversation_id) {
            return Err(Error::conflict(
                "Conversation configuration is still being initialized",
            ));
        }
        Ok(self
            .ports()
            .configuration
            .profile_apply(ProfileApply {
                conversation_id: conversation_id.to_owned(),
                confirmation,
                plan_tool_call_id: None,
            })
            .await?)
    }

    pub async fn preview_agent_profile(&self, id: &str, profile: &str) -> Result<Value> {
        Ok(self
            .ports()
            .configuration
            .profile_preview(id, profile)
            .await?)
    }

    /// Fences workers and runs until the deletion is done; damaged history is not
    /// settled.
    async fn discard(
        &self,
        ids: &[String],
        remove: impl Future<Output = Result<()>>,
    ) -> Result<()> {
        let keys = ids.to_vec();
        let (slots, calls) = self
            .unit(move |unit| {
                let mut slots = Vec::new();
                let mut calls = Vec::new();
                for id in &keys {
                    calls.extend(store::tool_calls::ids(unit.db, id)?);
                    unit.engine.cancel_warming(id);
                    unit.engine.cancel_queued_compaction(id);
                    unit.stopping.insert(id.clone());
                    let key = id.clone();
                    unit.memory(move |live| *live.stopping.entry(key).or_default() += 1);
                }
                let live = unit.engine.live();
                for id in &keys {
                    if let Some(slot) = live.slots.get(id) {
                        slot.cancel.cancel(crate::live::Reason::Discard);
                        slots.push(slot.done.clone());
                    }
                }
                Ok((slots, calls))
            })
            .await?;
        let keys = ids.to_vec();
        let commands = self
            .read_db(move |db| {
                let mut commands = Vec::new();
                for id in &keys {
                    commands.extend(store::async_bash::ids(db, id)?);
                }
                Ok(commands)
            })
            .await;
        let remove = async move {
            self.discard_commands(&commands?).await?;
            for mut done in slots {
                let _ = done.changed().await;
            }
            remove.await
        };
        let removed = self.discard_calls(&calls, remove).await;
        let keys = ids.to_vec();
        self.unit(move |unit| {
            for id in &keys {
                unit.release_stopping(id);
            }
            Ok(())
        })
        .await?;
        removed
    }
}
