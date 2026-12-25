//! The handlers of projects, conversations, input and interactions over the
//! engine, until area 05 offers its own.

use std::future::Future;
use std::sync::Arc;

use futures::FutureExt;
use nerve_contracts::operations::*;
use nerve_contracts::{ApiError, Operation};
use nerve_core::ports::{ContextPatch, CreateConversation};
use nerve_core::{Configure, Engine, HistoryPage, NewProject};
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
    let (e, h) = (engine.clone(), hub.clone());
    on::<ProjectCreate, _, _, _>(registry, move |_, params| {
        let (engine, names) = (e.clone(), h.clone());
        async move {
            let project = NewProject {
                id: Some(params.id),
                name: params.name,
                directory: params.directory,
            };
            let created = engine.create_project(project).await.map_err(failed)?;
            names.project_named(&created.id, &created.name);
            Ok(created)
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
            Ok(transferred(events))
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
    let (e, h) = (engine.clone(), hub.clone());
    on::<ConversationStop, _, _, _>(registry, move |_, params| {
        let engine = e.clone();
        h.user_stopped(&params.conversation_id);
        async move {
            engine.stop(&params.conversation_id).await.map_err(failed)?;
            Ok(Value::Null)
        }
    })?;
    command!(registry, engine, ConversationPause, pause);
    command!(registry, engine, ConversationResume, resume);
    command!(registry, engine, ConversationContinue, continue_run);
    command!(registry, engine, ConversationForcePush, force_push);
    command!(registry, engine, ConversationDelete, delete_conversation);
    command!(registry, engine, ConversationCompact, compact);
    let e = engine.clone();
    on::<ConversationCancelCompaction, _, _, _>(registry, move |_, params| {
        let engine = e.clone();
        async move {
            engine.cancel_compaction(&params.conversation_id);
            Ok(Value::Null)
        }
    })?;
    register_history(registry, engine, hub)?;
    Ok(())
}

/// Reading and editing a conversation's history, its projects and commands.
fn register_history(
    registry: &mut dyn OperationRegistry,
    engine: &Engine,
    hub: &Arc<Hub>,
) -> Result<(), RegisterError> {
    macro_rules! call {
        ($op:ty, $engine:ident, $params:ident, $body:expr) => {{
            let engine = engine.clone();
            on::<$op, _, _, _>(registry, move |_, $params| {
                let $engine = engine.clone();
                async move { $body }
            })?;
        }};
    }
    call!(ConversationGetHistory, engine, params, {
        let page = HistoryPage {
            head_event_id: None,
            before_event_id: params.before_event_id,
            limit: i64::try_from(params.limit).ok(),
        };
        let events = engine
            .history_page(&params.conversation_id, page)
            .await
            .map_err(failed)?;
        Ok(transferred(events))
    });
    call!(ConversationGetTree, engine, params, {
        engine.tree(&params.conversation_id).await.map_err(failed)
    });
    call!(ConversationGetUsage, engine, params, {
        engine.usage(&params.conversation_id).await.map_err(failed)
    });
    call!(ConversationUpdate, engine, params, {
        engine
            .update_conversation(&params.conversation_id, params.patch)
            .await
            .map_err(failed)?;
        Ok(Value::Null)
    });
    call!(ConversationConfigure, engine, params, {
        let patch = Configure {
            context: ContextPatch {
                system_prompt: params.patch.system_prompt,
                instructions: params.patch.instructions,
            },
            working_directory: params.patch.working_directory,
        };
        engine
            .configure(&params.conversation_id, patch)
            .await
            .map_err(failed)?;
        Ok(Value::Null)
    });
    call!(ConversationSelectHead, engine, params, {
        engine
            .select_head(&params.conversation_id, params.event_id)
            .await
            .map_err(failed)?;
        Ok(Value::Null)
    });
    call!(ConversationFork, engine, params, {
        engine
            .fork(&params.conversation_id, &params.event_id)
            .await
            .map_err(failed)
    });
    call!(ConversationSetAgentProfile, engine, params, {
        let confirmation =
            serde_json::to_value(&params).map_err(|error| ApiError::internal(error.to_string()))?;
        engine
            .set_agent_profile(&params.conversation_id, confirmation)
            .await
            .map_err(failed)
    });
    call!(ProjectGet, engine, params, {
        let projects = engine.list_projects().await.map_err(failed)?;
        projects
            .into_iter()
            .find(|project| project.id == params.project_id)
            .ok_or_else(|| ApiError::new(404, "NOT_FOUND", "Project not found"))
    });
    let (e, h) = (engine.clone(), hub.clone());
    on::<ProjectUpdate, _, _, _>(registry, move |_, params| {
        let (engine, names) = (e.clone(), h.clone());
        async move {
            let patch = params.patch;
            let project = engine
                .update_project(&params.project_id, patch.name, patch.directory)
                .await
                .map_err(failed)?;
            names.project_named(&project.id, &project.name);
            Ok(project)
        }
    })?;
    call!(ProjectDelete, engine, params, {
        engine
            .delete_project(&params.project_id)
            .await
            .map_err(failed)?;
        Ok(Value::Null)
    });
    call!(ToolCallGetDetails, engine, params, {
        let (agent_projection, result) = engine
            .tool_call_details(&params.conversation_id, &params.tool_call_id)
            .await
            .map_err(failed)?;
        Ok(json!({ "agentProjection": agent_projection, "result": result }))
    });
    call!(InputCancel, engine, params, {
        engine
            .cancel_input(&params.input_id)
            .await
            .map_err(failed)?;
        Ok(Value::Null)
    });
    call!(AsyncBashLogs, engine, params, {
        let (bash, page) = engine
            .command_log_page(
                &params.conversation_id,
                &params.bash_id,
                params.offset,
                params.limit,
            )
            .await
            .map_err(failed)?;
        Ok(json!({
            "bash": bash,
            "page": {
                "text": page.text,
                "offset": page.offset,
                "nextOffset": page.next_offset,
                "totalBytes": page.total_bytes,
            },
        }))
    });
    call!(AsyncBashCancel, engine, params, {
        engine
            .cancel_command(&params.bash_id)
            .await
            .map_err(failed)?;
        Ok(Value::Null)
    });
    Ok(())
}

fn transferred(events: Vec<nerve_core::Event>) -> Vec<nerve_core::Event> {
    events
        .into_iter()
        .map(nerve_core::Event::transferred)
        .collect()
}
