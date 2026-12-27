//! Names a conversation after its first prompt: at once with the derived title, later with
//! one a model writes, unless the title changed in the meantime.

use super::NEW_TITLE;
use super::title::{derive_title, has_meaningful_input, prepare_input, validate_title};
use crate::engine::Engine;
use crate::error::Result;
use crate::ports::TitleRequest;
use crate::store;
use crate::unit::Unit;
use nerve_contracts::{ConversationEventType, ConversationUpdateParamsPatch};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(crate) struct TitleState {
    /// Root conversations created without a title, until their first prompt.
    candidates: HashSet<String>,
    /// Advances with every title change, which discards an answer still on its way.
    tokens: HashMap<String, u64>,
}

impl Engine {
    pub(crate) fn title_candidate(&self, conversation_id: &str) {
        self.titles().candidates.insert(conversation_id.to_owned());
    }

    pub(crate) fn forget_title(&self, conversation_id: &str) {
        let mut titles = self.titles();
        *titles.tokens.entry(conversation_id.to_owned()).or_default() += 1;
        titles.candidates.remove(conversation_id);
    }

    fn title_token(&self, conversation_id: &str) -> Option<u64> {
        self.titles().tokens.get(conversation_id).copied()
    }
}

impl Unit<'_> {
    pub(crate) fn auto_title(&mut self, conversation_id: &str) {
        if let Err(error) = self.derive_first_title(conversation_id) {
            tracing::warn!(conversation_id, %error, "could not title the conversation");
        }
    }

    fn derive_first_title(&mut self, id: &str) -> Result<()> {
        let unnamed = store::conversations::get(self.db, id)?.is_some_and(|c| c.title == NEW_TITLE);
        if !unnamed {
            return Ok(());
        }
        let mut messages = store::events::since(self.db, id, 0)?
            .into_iter()
            .filter(|event| event.kind == ConversationEventType::UserMessage);
        let Some(first) = messages.next() else {
            return Ok(());
        };
        let only = messages.next().is_none();
        let prompt = first.text("originalText").unwrap_or_default();
        let candidate = self.engine.titles().candidates.remove(id);
        self.update_conversation(
            id,
            &ConversationUpdateParamsPatch {
                title: Some(derive_title(prompt)),
                pinned: None,
                completed: None,
                clear_status: None,
            },
        )?;
        let setting = self.engine.ports().titles.title_settings();
        let Some(model) = setting
            .model
            .filter(|_| setting.enabled && candidate && only)
        else {
            return Ok(());
        };
        let text = prepare_input(prompt);
        if !has_meaningful_input(&text) {
            return Ok(());
        }
        let request = TitleRequest {
            conversation_id: id.to_owned(),
            source_message_id: first.id.clone(),
            model,
            text,
        };
        let token = self.engine.title_token(id);
        self.after(move |engine| {
            let engine = engine.clone();
            engine.clone().spawn_untracked(async move {
                // A background failure never affects a run.
                let _ = engine.generate_title(request, token).await;
            });
        });
        Ok(())
    }
}

impl Engine {
    async fn generate_title(&self, request: TitleRequest, token: Option<u64>) -> Result<()> {
        let (id, model, text) = (
            request.conversation_id.clone(),
            request.model.clone(),
            request.text.clone(),
        );
        let output = self.ports().titles.generate_title(request).await?;
        let Some(title) = validate_title(&output, &text) else {
            return Ok(());
        };
        self.unit(move |unit| {
            let current = unit.engine.ports().titles.title_settings();
            let same = current.model.is_some_and(|current| {
                current.provider == model.provider && current.model_id == model.model_id
            });
            if !store::conversations::exists(unit.db, &id)?
                || unit.engine.title_token(&id) != token
                || !current.enabled
                || !same
            {
                return Ok(());
            }
            unit.engine.forget_title(&id);
            store::conversations::modify(unit.db, &id, |conversation| {
                conversation.title = title.clone();
            })?;
            unit.publish_summary(&id);
            Ok(())
        })
        .await
    }
}
