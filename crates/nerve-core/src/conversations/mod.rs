//! Projects and conversations: creation and the snapshot clients load.

mod auto_title;
mod fork;
mod manage;
mod references;
mod title;
pub use title::validate_title;

pub(crate) use auto_title::TitleState;

pub use manage::{Configure, PreviewTarget};

use crate::change::Change;
use crate::engine::Engine;
use crate::error::{Error, Result};
use crate::ports::CreateConversation;
use crate::store;
use nerve_contracts::{
    Conversation, ConversationHistoryConfig, ConversationSnapshot, ConversationStatus, Project,
};
use tokio::sync::watch;

const NEW_TITLE: &str = "New Conversation";

#[derive(Debug, Clone, Default)]
pub struct NewProject {
    pub id: Option<String>,
    pub name: String,
    pub directory: String,
}

impl Engine {
    /// Repeating a creation with the same id returns the project.
    pub async fn create_project(&self, input: NewProject) -> Result<Project> {
        let id = input.id.unwrap_or_else(|| self.new_id("proj"));
        let now = self.now();
        self.unit(move |unit| {
            if let Some(existing) = store::projects::get(unit.db, &id)? {
                if existing.name != input.name || existing.directory != input.directory {
                    return Err(Error::conflict("Project ID already in use"));
                }
                return Ok(existing);
            }
            let project = Project {
                id,
                name: input.name,
                directory: input.directory,
                created_at: now.clone(),
                updated_at: now,
            };
            store::projects::insert(unit.db, &project)?;
            Ok(project)
        })
        .await
    }

    pub async fn list_projects(&self) -> Result<Vec<Project>> {
        self.read_db(store::projects::list).await
    }

    pub(crate) fn history_config(
        &self,
        id: &str,
        working_directory: String,
    ) -> ConversationHistoryConfig {
        let context = self.ports().configuration.history_context(id);
        ConversationHistoryConfig {
            conversation_id: id.to_owned(),
            model: None,
            reasoning_level: None,
            system_prompt: context.system_prompt,
            instructions: context.instructions,
            permission_rule_set_id: None,
            agent_profile: None,
            working_directory,
        }
    }

    pub async fn snapshot(&self, id: &str) -> Result<ConversationSnapshot> {
        let key = id.to_owned();
        let engine = self.clone();
        self.unit(move |unit| {
            let missing = || Error::not_found(format!("Conversation not found: {key}"));
            let conversation = store::conversations::get(unit.db, &key)?.ok_or_else(missing)?;
            let context = store::conversations::context(unit.db, &key)?.ok_or_else(missing)?;
            let (children, failures) =
                store::conversations::list(unit.db, &conversation.project_id, Some(&key))?;
            for (child, message) in failures {
                unit.report_failure(&child, "listConversations", &Error::internal(message));
            }
            Ok(ConversationSnapshot {
                compaction: engine.compaction(&key).map(Some),
                last_sequence: store::events::last_sequence(unit.db, &key)?,
                config: engine.history_config(&key, context.working_directory),
                tool_calls: store::tool_calls::list(unit.db, &key)?,
                queue: store::inputs::list(unit.db, &key)?,
                async_bash: store::async_bash::list(unit.db, &key)?,
                children,
                conversation,
            })
        })
        .await
    }

    /// No history and no queued input: nothing shows that creation ever finished.
    pub(crate) async fn is_blank(&self, id: &str) -> Result<bool> {
        let id = id.to_owned();
        self.read_db(move |db| {
            Ok(store::events::last_sequence(db, &id)? == 0
                && store::inputs::list(db, &id)?.is_empty())
        })
        .await
    }

    pub(crate) fn is_creating(&self, id: &str) -> bool {
        self.live().creating.contains_key(id)
    }

    /// Creates a conversation with its configuration. A repeated creation with the same
    /// id returns it, and finishes one a crash interrupted.
    pub async fn create_conversation(
        &self,
        mut input: CreateConversation,
    ) -> Result<ConversationSnapshot> {
        let id = match &input.id {
            Some(id) => id.clone(),
            None => self.new_id("conv"),
        };
        input.id = Some(id.clone());
        let done = loop {
            let (done, running) = watch::channel(());
            let pending = {
                let mut live = self.live();
                let pending = live.creating.get(&id).cloned();
                if pending.is_none() {
                    live.creating.insert(id.clone(), running);
                }
                pending
            };
            match pending {
                Some(mut pending) => {
                    let _ = pending.changed().await;
                }
                None => break done,
            }
        };
        let created = self.create_and_apply(&id, input).await;
        self.live().creating.remove(&id);
        drop(done);
        created?;
        self.snapshot(&id).await
    }

    async fn create_and_apply(&self, id: &str, input: CreateConversation) -> Result<()> {
        let key = id.to_owned();
        let existing = self
            .read_db(move |db| store::conversations::get(db, &key))
            .await?;
        let configuration = &self.ports().configuration;
        match existing {
            Some(existing) => {
                if existing.project_id != input.project_id
                    || existing.parent_conversation_id != input.parent_conversation_id
                    || existing.parent_tool_call_id != input.parent_tool_call_id
                {
                    return Err(Error::conflict("Conversation ID already in use"));
                }
                // A crash can leave the row without configuration.
                if !self.is_blank(id).await? {
                    return Ok(());
                }
            }
            None => {
                let defaults = configuration.prepare_creation(&input).await?;
                self.insert_conversation(id, &input, defaults.working_directory)
                    .await?;
            }
        }
        if let Err(error) = configuration.initialize_conversation(id, &input).await {
            self.delete_created(id).await?;
            return Err(error.into());
        }
        Ok(())
    }

    async fn insert_conversation(
        &self,
        id: &str,
        input: &CreateConversation,
        default_directory: String,
    ) -> Result<()> {
        let now = self.now();
        let row = Conversation {
            id: id.to_owned(),
            project_id: input.project_id.clone(),
            parent_conversation_id: input.parent_conversation_id.clone(),
            parent_tool_call_id: input.parent_tool_call_id.clone(),
            head_event_id: None,
            title: input.title.clone().unwrap_or_else(|| NEW_TITLE.to_owned()),
            status: ConversationStatus::Idle,
            status_event_sequence: 0,
            status_cleared_at: None,
            paused: false,
            next_input_sequence: 1,
            pinned_at: None,
            completed_at: None,
            last_user_message_at: None,
            created_at: now.clone(),
            updated_at: now,
        };
        let working_directory = input.working_directory.clone().unwrap_or(default_directory);
        let engine = self.clone();
        self.unit(move |unit| {
            if store::projects::get(unit.db, &row.project_id)?.is_none() {
                return Err(Error::not_found("Project not found"));
            }
            store::conversations::insert(unit.db, &row, &working_directory)?;
            if row.parent_conversation_id.is_none() && row.title == NEW_TITLE {
                engine.title_candidate(&row.id);
            }
            unit.publish_summary(&row.id);
            let mut config = engine.history_config(&row.id, working_directory);
            let summary = engine.ports().configuration.summary(&row.id);
            config.model = summary.model;
            config.reasoning_level = summary.reasoning_level;
            config.permission_rule_set_id = summary.permission_rule_set_id;
            config.agent_profile = summary.agent_profile;
            unit.publish(Change::ConfigChanged {
                conversation_id: row.id,
                config: Box::new(config),
            });
            Ok(())
        })
        .await
    }

    /// Removes a conversation whose configuration could not be written.
    async fn delete_created(&self, id: &str) -> Result<()> {
        let id = id.to_owned();
        self.unit(move |unit| {
            store::conversations::delete(unit.db, &id)?;
            unit.publish(Change::ConversationDeleted {
                conversation_id: id,
            });
            Ok(())
        })
        .await
    }
}
