//! The handlers of projects, conversations, input and interactions over the
//! engine, until area 05 offers its own.

use std::future::Future;
use std::sync::Arc;

use futures::FutureExt;
use nerve_contracts::operations::*;
use nerve_contracts::{ApiError, Operation};
use nerve_core::ports::{ContextPatch, CreateConversation};
use nerve_core::{Engine, NewProject};
use nerve_protocol::ports::{Ctx, InvalidParams, OperationRegistry, RegisterError};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::ws::hub::Hub;

fn failed(error: nerve_core::Error) -> ApiError {
    ApiError::internal(error.message)
}

fn on<O, F, Fut, T>(registry: &mut dyn OperationRegistry, handler: F) -> Result<(), RegisterError>
where
    O: Operation,
    O::Params: DeserializeOwned + Send + 'static,
    T: Serialize,
    F: Fn(Ctx, O::Params) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<T, ApiError>> + Send + 'static,
{
    registry.add(
        O::METHOD,
        Arc::new(move |ctx, params| {
            let params = params.unwrap_or_else(|| json!({}));
            let params = serde_json::from_value(params).map_err(|_| InvalidParams)?;
            let call = handler(ctx, params);
            Ok(async move {
                serde_json::to_value(call.await?)
                    .map_err(|error| ApiError::internal(error.to_string()))
            }
            .boxed())
        }),
    )
}

/// Registers one operation on `$engine` whose params name a conversation.
macro_rules! command {
    ($registry:ident, $engine:ident, $op:ty, $method:ident) => {{
        let engine = $engine.clone();
        on::<$op, _, _, _>($registry, move |_, params| {
            let engine = engine.clone();
            async move {
                engine
                    .$method(&params.conversation_id)
                    .await
                    .map_err(failed)?;
                Ok(Value::Null)
            }
        })?;
    }};
}

pub fn register(
    registry: &mut dyn OperationRegistry,
    engine: &Engine,
    hub: &Arc<Hub>,
) -> Result<(), RegisterError> {
    let e = engine.clone();
    on::<ProjectCreate, _, _, _>(registry, move |_, params| {
        let engine = e.clone();
        async move {
            let project = NewProject {
                id: Some(params.id),
                name: params.name,
                directory: params.directory,
            };
            engine.create_project(project).await.map_err(failed)
        }
    })?;
    let e = engine.clone();
    on::<ProjectList, _, _, _>(registry, move |_, _| {
        let engine = e.clone();
        async move { engine.list_projects().await.map_err(failed) }
    })?;
    let (e, h) = (engine.clone(), hub.clone());
    on::<ConversationCreate, _, _, _>(registry, move |ctx, params| {
        let engine = e.clone();
        h.watch(ctx.monitor_owner.as_deref(), &params.project_id);
        async move {
            let config = params.config;
            let input = CreateConversation {
                id: Some(params.id),
                project_id: params.project_id,
                parent_conversation_id: params.parent_conversation_id.flatten(),
                title: Some(params.title),
                context: ContextPatch {
                    system_prompt: config.system_prompt,
                    ..ContextPatch::default()
                },
                overrides: params.overrides,
                ..CreateConversation::default()
            };
            engine.create_conversation(input).await.map_err(failed)
        }
    })?;
    let (e, h) = (engine.clone(), hub.clone());
    on::<ConversationList, _, _, _>(registry, move |ctx, params| {
        let engine = e.clone();
        h.watch(ctx.monitor_owner.as_deref(), &params.project_id);
        async move {
            let parent = params.parent_conversation_id.flatten();
            engine
                .list_conversations(&params.project_id, parent.as_deref())
                .await
                .map_err(failed)
        }
    })?;
    let (e, h) = (engine.clone(), hub.clone());
    on::<ConversationGetSnapshot, _, _, _>(registry, move |ctx, params| {
        let (engine, hub) = (e.clone(), h.clone());
        async move {
            let snapshot = engine
                .snapshot(&params.conversation_id)
                .await
                .map_err(failed)?;
            hub.watch(
                ctx.monitor_owner.as_deref(),
                &snapshot.conversation.project_id,
            );
            Ok(snapshot)
        }
    })?;
    let e = engine.clone();
    on::<ConversationGetEventsSince, _, _, _>(registry, move |_, params| {
        let engine = e.clone();
        async move {
            let events = engine
                .events_since(&params.conversation_id, params.sequence)
                .await
                .map_err(failed)?;
            Ok(events
                .into_iter()
                .map(nerve_core::Event::transferred)
                .collect::<Vec<_>>())
        }
    })?;
    let e = engine.clone();
    on::<InputSubmit, _, _, _>(registry, move |_, params| {
        let engine = e.clone();
        async move {
            engine.submit_input(params).await.map_err(failed)?;
            Ok(Value::Null)
        }
    })?;
    let e = engine.clone();
    on::<InteractionResolve, _, _, _>(registry, move |_, params| {
        let engine = e.clone();
        async move { engine.resolve_interaction(params).await.map_err(failed) }
    })?;
    command!(registry, engine, ConversationStop, stop);
    command!(registry, engine, ConversationPause, pause);
    command!(registry, engine, ConversationResume, resume);
    command!(registry, engine, ConversationContinue, continue_run);
    command!(registry, engine, ConversationForcePush, force_push);
    command!(registry, engine, ConversationDelete, delete_conversation);
    Ok(())
}
