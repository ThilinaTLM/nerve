//! The handlers of projects, conversations, input and interactions over the
//! engine, until `nerve-core` offers its own.

use std::future::Future;
use std::sync::Arc;

use futures::FutureExt;
use nerve_config::resources::reload_blocked;
use nerve_contracts::operations::*;
use nerve_contracts::{
    ApiError, Contract, ConversationPreviewSystemPromptParams, InteractionResolveParams,
    InteractionResolveResult, Operation,
};
use nerve_core::ports::{ContextPatch, CreateConversation};
use nerve_core::{Configure, Engine, HistoryPage, NewProject, PreviewTarget};
use nerve_protocol::ports::{Ctx, InvalidParams, OperationRegistry, RegisterError, read_params};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::adapters::titles::Titles;
use crate::effects::Effects;
use crate::ws::hub::Hub;

/// Clients learn a missing asset by its code; every other failure is internal.
fn failed(error: nerve_core::Error) -> ApiError {
    if error.message == "Asset not found." {
        return ApiError::new(404, "RESOURCE_NOT_FOUND", error.message);
    }
    ApiError::internal(error.message)
}

fn on<O, F, Fut, T>(registry: &mut dyn OperationRegistry, handler: F) -> Result<(), RegisterError>
where
    O: Operation,
    O::Params: Contract + DeserializeOwned + Send + 'static,
    T: Serialize,
    F: Fn(Ctx, O::Params) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<T, ApiError>> + Send + 'static,
{
    on_json::<O, _, _>(registry, move |ctx, params| {
        let call = handler(ctx, params);
        async move { serde_json::to_value(call.await?).map_err(unserializable) }
    })
}

/// [`on`] for a handler whose result is JSON already: `to_value` would copy it.
fn on_json<O, F, Fut>(registry: &mut dyn OperationRegistry, handler: F) -> Result<(), RegisterError>
where
    O: Operation,
    O::Params: Contract + DeserializeOwned + Send + 'static,
    F: Fn(Ctx, O::Params) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<Value, ApiError>> + Send + 'static,
{
    registry.add(
        O::METHOD,
        Arc::new(move |ctx, params| {
            let params =
                serde_json::from_value(read_params::<O>(params)?).map_err(|_| InvalidParams)?;
            Ok(handler(ctx, params).boxed())
        }),
    )
}

fn unserializable(error: serde_json::Error) -> ApiError {
    ApiError::internal(error.to_string())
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

/// Adds to the engine what the configuration has to do around a resolution.
async fn resolve_interaction(
    engine: &Engine,
    effects: &Effects,
    params: InteractionResolveParams,
) -> Result<InteractionResolveResult, ApiError> {
    let resolution = serde_json::to_value(&params.resolution)
        .map_err(|error| ApiError::internal(error.to_string()))?;
    // "Retry" on a blocked call first reads the documents it names from disk.
    // Loaded documents are otherwise kept, so nothing else would see a fix.
    if resolution["kind"] == "configuration_blocked"
        && resolution["decision"] == "retry"
        && let Some((agents, permissions)) = effects.configuration()
        && let Some((conversation, diagnostics)) = blocked(engine, &params.tool_call_id).await?
    {
        reload_blocked(agents, permissions, &conversation, &diagnostics)
            .await
            .map_err(|error| ApiError::internal(error.to_string()))?;
        // The reload may already have retried or settled this very call.
        if blocked(engine, &params.tool_call_id).await?.is_none() {
            return serde_json::from_value(json!({ "status": "resolved" }))
                .map_err(|error| ApiError::internal(error.to_string()));
        }
    }
    let persisted = resolution["kind"] == "approval" && !resolution["persistScope"].is_null();
    let result = engine.resolve_interaction(params).await.map_err(failed)?;
    // "Always allow" changed the rules, so blocked work may now pass.
    if persisted {
        effects.configuration_published();
    }
    Ok(result)
}

/// The conversation and diagnostics of a call that waits for its configuration.
async fn blocked(engine: &Engine, id: &str) -> Result<Option<(String, Vec<Value>)>, ApiError> {
    let Some(call) = engine.tool_call(id).await.map_err(failed)? else {
        return Ok(None);
    };
    let call = serde_json::to_value(call).map_err(|error| ApiError::internal(error.to_string()))?;
    let interaction = &call["interaction"];
    if interaction["kind"] != "configuration_blocked" {
        return Ok(None);
    }
    let diagnostics = interaction["request"]["diagnostics"].as_array();
    let conversation = call["conversationId"].as_str().unwrap_or_default();
    Ok(Some((
        conversation.to_owned(),
        diagnostics.cloned().unwrap_or_default(),
    )))
}

pub fn register(
    registry: &mut dyn OperationRegistry,
    engine: &Engine,
    hub: &Arc<Hub>,
    effects: &Arc<Effects>,
) -> Result<(), RegisterError> {
    let (e, h, changed) = (engine.clone(), hub.clone(), effects.clone());
    on::<ProjectCreate, _, _, _>(registry, move |ctx, params| {
        let (engine, names) = (e.clone(), h.clone());
        let changed = changed.clone();
        async move {
            let project = NewProject {
                id: Some(params.id),
                name: params.name,
                directory: params.directory,
            };
            let created = engine.create_project(project).await.map_err(failed)?;
            names.project_named(&created.id, &created.name);
            names.watch(ctx.monitor_owner.as_deref(), &created.id);
            changed.projects_changed();
            Ok(created)
        }
    })?;
    let (e, h) = (engine.clone(), hub.clone());
    on::<ProjectList, _, _, _>(registry, move |ctx, _| {
        let (engine, hub) = (e.clone(), h.clone());
        async move {
            let projects = engine.list_projects().await.map_err(failed)?;
            for project in &projects {
                hub.watch(ctx.monitor_owner.as_deref(), &project.id);
            }
            Ok(projects)
        }
    })?;
    let (e, h) = (engine.clone(), hub.clone());
    on::<ConversationCreate, _, _, _>(registry, move |ctx, params| {
        let (engine, hub) = (e.clone(), h.clone());
        h.watch(ctx.monitor_owner.as_deref(), &params.project_id);
        async move {
            let config = params.config;
            let input = CreateConversation {
                id: Some(params.id),
                project_id: params.project_id,
                parent_conversation_id: params.parent_conversation_id.flatten(),
                title: Some(params.title),
                working_directory: config.working_directory,
                context: ContextPatch {
                    system_prompt: config.system_prompt,
                    instructions: config.instructions,
                },
                overrides: params.overrides,
                agent_profile: params.agent_profile,
                ..CreateConversation::default()
            };
            let mut snapshot = engine.create_conversation(input).await.map_err(failed)?;
            hub.cached_snapshot(&mut snapshot).await;
            Ok(snapshot)
        }
    })?;
    let (e, h) = (engine.clone(), hub.clone());
    on::<ConversationList, _, _, _>(registry, move |ctx, params| {
        let (engine, hub) = (e.clone(), h.clone());
        h.watch(ctx.monitor_owner.as_deref(), &params.project_id);
        async move {
            let parent = params.parent_conversation_id.flatten();
            let mut rows = engine
                .list_conversations(&params.project_id, parent.as_deref())
                .await
                .map_err(failed)?;
            for row in &mut rows {
                hub.cached_summary(row);
            }
            Ok(rows)
        }
    })?;
    let (e, h) = (engine.clone(), hub.clone());
    on::<ConversationGetSnapshot, _, _, _>(registry, move |_, params| {
        let (engine, hub) = (e.clone(), h.clone());
        async move {
            let mut snapshot = engine
                .snapshot(&params.conversation_id)
                .await
                .map_err(failed)
                .map_err(|mut error| {
                    // Loading the configuration fails first in the reference, without the id.
                    if error.message.starts_with("Conversation not found") {
                        error.message = "Conversation not found".to_owned();
                    }
                    error
                })?;
            hub.cached_snapshot(&mut snapshot).await;
            Ok(snapshot)
        }
    })?;
    let e = engine.clone();
    on_json::<ConversationGetEventsSince, _, _>(registry, move |_, params| {
        let engine = e.clone();
        async move {
            let events = engine
                .events_since(&params.conversation_id, params.sequence)
                .await
                .map_err(failed)?;
            events_json(events)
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
    let (e, changed) = (engine.clone(), effects.clone());
    on::<InteractionResolve, _, _, _>(registry, move |_, params| {
        let (engine, effects) = (e.clone(), changed.clone());
        async move { resolve_interaction(&engine, &effects, params).await }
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
    register_history(registry, engine, hub, effects)?;
    Ok(())
}

/// The previews, the response retry and the title test.
pub fn register_previews(
    registry: &mut dyn OperationRegistry,
    engine: &Engine,
    titles: &Titles,
) -> Result<(), RegisterError> {
    let e = engine.clone();
    on::<ConversationPreviewSystemPrompt, _, _, _>(registry, move |_, params| {
        let engine = e.clone();
        async move {
            let preview = engine
                .preview_system_prompt(preview_target(params))
                .await
                .map_err(failed)?;
            Ok(public_preview(preview))
        }
    })?;
    let e = engine.clone();
    on::<ConversationPreviewAgentProfile, _, _, _>(registry, move |_, params| {
        let engine = e.clone();
        async move {
            engine
                .preview_agent_profile(&params.conversation_id, &params.profile)
                .await
                .map_err(failed)
        }
    })?;
    let e = engine.clone();
    on::<ConversationRetryResponse, _, _, _>(registry, move |_, params| {
        let engine = e.clone();
        async move {
            engine.retry_response(&params.conversation_id);
            Ok(Value::Null)
        }
    })?;
    let titles = titles.clone();
    on::<ConversationTitlesTest, _, _, _>(registry, move |_, _| {
        let titles = titles.clone();
        async move { Ok(titles.test().await) }
    })?;
    Ok(())
}

fn preview_target(params: ConversationPreviewSystemPromptParams) -> PreviewTarget {
    match params {
        ConversationPreviewSystemPromptParams::Variant0(saved) => {
            PreviewTarget::Saved(saved.conversation_id)
        }
        ConversationPreviewSystemPromptParams::Variant1(new) => {
            let (system_prompt, instructions, working_directory) =
                new.config.map_or((None, None, None), |config| {
                    (
                        config.system_prompt,
                        config.instructions,
                        config.working_directory,
                    )
                });
            PreviewTarget::New {
                project_id: new.project_id,
                context: ContextPatch {
                    system_prompt,
                    instructions,
                },
                working_directory,
                overrides: Some(new.overrides),
                agent_profile: new.agent_profile,
            }
        }
    }
}

/// Only what the model receives of each tool.
fn public_preview(mut preview: Value) -> Value {
    if let Some(tools) = preview.get_mut("tools").and_then(Value::as_array_mut) {
        for tool in tools.iter_mut().filter_map(Value::as_object_mut) {
            tool.retain(|key, _| key != "label");
        }
    }
    preview
}

/// Reading and editing a conversation's history, its projects and commands.
fn register_history(
    registry: &mut dyn OperationRegistry,
    engine: &Engine,
    hub: &Arc<Hub>,
    effects: &Arc<Effects>,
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
    let e = engine.clone();
    on_json::<ConversationGetHistory, _, _>(registry, move |_, params| {
        let engine = e.clone();
        async move {
            let page = HistoryPage {
                head_event_id: None,
                before_event_id: params.before_event_id,
                limit: i64::try_from(params.limit).ok(),
            };
            let events = engine
                .history_page(&params.conversation_id, page)
                .await
                .map_err(failed)?;
            events_json(events)
        }
    })?;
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
    let (e, h) = (engine.clone(), hub.clone());
    on::<ConversationFork, _, _, _>(registry, move |_, params| {
        let (engine, hub) = (e.clone(), h.clone());
        async move {
            let mut snapshot = engine
                .fork(&params.conversation_id, &params.event_id)
                .await
                .map_err(failed)?;
            // Fills the fork's display summary, as for any existing conversation.
            hub.resolve_summary(&snapshot.conversation.id).await;
            hub.cached_snapshot(&mut snapshot).await;
            Ok(snapshot)
        }
    })?;
    call!(ConversationSetAgentProfile, engine, params, {
        let confirmation =
            serde_json::to_value(&params).map_err(|error| ApiError::internal(error.to_string()))?;
        engine
            .set_agent_profile(&params.conversation_id, confirmation)
            .await
            .map_err(failed)
    });
    let (e, h) = (engine.clone(), hub.clone());
    on::<ProjectGet, _, _, _>(registry, move |ctx, params| {
        let (engine, hub) = (e.clone(), h.clone());
        async move {
            hub.watch(ctx.monitor_owner.as_deref(), &params.project_id);
            let projects = engine.list_projects().await.map_err(failed)?;
            projects
                .into_iter()
                .find(|project| project.id == params.project_id)
                .ok_or_else(|| ApiError::new(404, "NOT_FOUND", "Project not found"))
        }
    })?;
    let (e, h, changed) = (engine.clone(), hub.clone(), effects.clone());
    on::<ProjectUpdate, _, _, _>(registry, move |_, params| {
        let (engine, names) = (e.clone(), h.clone());
        let changed = changed.clone();
        async move {
            let patch = params.patch;
            let project = engine
                .update_project(&params.project_id, patch.name, patch.directory)
                .await
                .map_err(failed)?;
            names.project_named(&project.id, &project.name);
            changed.projects_changed();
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

fn events_json(events: Vec<nerve_core::Event>) -> Result<Value, ApiError> {
    events
        .into_iter()
        .map(nerve_core::Event::into_json)
        .collect::<Result<_, _>>()
        .map(Value::Array)
        .map_err(unserializable)
}
