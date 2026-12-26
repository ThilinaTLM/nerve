//! `subagent_prompt`, `subagent_status` and `subagent_stop`.

use super::{name_key, profile_of, report, running_commands, status};
use crate::background::millis;
use crate::engine::Engine;
use crate::error::{Error, Result};
use crate::ports::{CreateConversation, PortError, ResolvedProfile};
use crate::store;
use nerve_compat::text;
use nerve_contracts::{
    ConversationStatus, ConversationSummary, InputSubmitParams, ToolCall, ToolCallOrigin,
};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

const BATCH_LIMIT: usize = 10;

fn string(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn failed(error: impl Into<Error>) -> PortError {
    PortError::new(error.into().message)
}

struct Planned {
    assignment: Value,
    existing: Option<ConversationSummary>,
    /// Set for an existing child that a crash may have left unconfigured.
    unfinished: Option<String>,
}

fn state_of(child: &ConversationSummary) -> &'static str {
    match child.status {
        ConversationStatus::Running => "running",
        ConversationStatus::Waiting => "waiting",
        _ if child.paused => "stopped",
        ConversationStatus::Failed => "failed",
        ConversationStatus::Interrupted => "interrupted",
        ConversationStatus::Idle => "idle",
    }
}

fn find<'a>(children: &'a [ConversationSummary], name: &str) -> Option<&'a ConversationSummary> {
    let key = name_key(name);
    children.iter().find(|child| name_key(&child.title) == key)
}

impl Engine {
    async fn children_of(&self, parent_id: &str) -> Result<Vec<ConversationSummary>> {
        let key = parent_id.to_owned();
        let parent = self
            .read_db(move |db| store::conversations::require(db, &key))
            .await?;
        self.list_conversations(&parent.project_id, Some(parent_id))
            .await
    }

    async fn child_profile(&self, child: &ConversationSummary) -> Result<Option<String>> {
        let Some(parent) = child.parent_conversation_id.clone() else {
            return Ok(None);
        };
        let title = child.title.clone();
        let call = child.parent_tool_call_id.clone();
        self.read_db(move |db| profile_of(db, &parent, &title, call.as_deref()))
            .await
    }

    async fn has_running_command(&self, id: &str) -> Result<bool> {
        let id = id.to_owned();
        self.read_db(move |db| Ok(!running_commands(db, &id)?.is_empty()))
            .await
    }

    /// When the open execution of a running child started.
    async fn running_since(&self, id: &str) -> Result<Option<String>> {
        let id = id.to_owned();
        self.read_db(move |db| {
            Ok(report::recent(db, &id)?
                .into_iter()
                .find(|event| {
                    event
                        .execution_state()
                        .is_some_and(|(transition, _)| transition == "started")
                })
                .map(|event| event.created_at))
        })
        .await
    }

    pub(crate) async fn subagent_prompt(
        &self,
        call: &ToolCall,
    ) -> std::result::Result<Value, PortError> {
        let parent_id = call.conversation_id.clone();
        let assignments = call
            .arguments
            .get("assignments")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let context = text::trim(
            call.arguments
                .get("context")
                .map(string)
                .unwrap_or_default(),
        );
        let (plan, resolved) = self.plan_assignments(&parent_id, &assignments).await?;
        let key = parent_id.clone();
        let project_id = self
            .read_db(move |db| Ok(store::conversations::require(db, &key)?.project_id))
            .await
            .map_err(failed)?;
        let mut lines: Vec<String> = Vec::new();
        let mut details = Vec::new();
        for (index, entry) in plan.iter().enumerate() {
            let outcome = self
                .assign(call, &project_id, context, entry, &resolved)
                .await;
            match outcome {
                Ok((detail, line)) => {
                    details.push(detail);
                    lines.push(line);
                }
                Err(error) => {
                    let reason = error.message;
                    for (at, entry) in plan[index..].iter().enumerate() {
                        let mut detail = Map::new();
                        detail.insert("name".into(), entry.assignment["name"].clone());
                        if let Some(profile) = entry.assignment.get("profile") {
                            detail.insert("profile".into(), profile.clone());
                        }
                        detail.insert("disposition".into(), "rejected".into());
                        let why = if at == 0 {
                            reason.as_str()
                        } else {
                            "Not queued because an earlier assignment failed."
                        };
                        detail.insert("reason".into(), why.into());
                        details.push(detail.into());
                    }
                    let done = if lines.is_empty() {
                        String::new()
                    } else {
                        format!("{}\n", lines.join("\n"))
                    };
                    return Err(PortError {
                        details: Some(json!({ "assignments": details })),
                        ..PortError::new(format!(
                            "{done}subagent_prompt rejected remaining assignments: {reason}"
                        ))
                    });
                }
            }
        }
        Ok(json!({
            "content": lines.join("\n"),
            "details": { "assignments": details },
        }))
    }

    /// Checks every assignment before anything is created or queued.
    async fn plan_assignments(
        &self,
        parent_id: &str,
        assignments: &[Value],
    ) -> std::result::Result<(Vec<Planned>, HashMap<String, ResolvedProfile>), PortError> {
        let delegation = &self.ports().delegation;
        let mut errors = Vec::new();
        if assignments.is_empty() || assignments.len() > BATCH_LIMIT {
            errors.push(format!("assignments must contain 1–{BATCH_LIMIT} items"));
        }
        let usable = delegation.usable_profiles(parent_id).await?;
        let children = self.children_of(parent_id).await.map_err(failed)?;
        let mut resolved = HashMap::new();
        let mut seen = HashSet::new();
        let mut plan = Vec::new();
        for (index, assignment) in assignments.iter().enumerate() {
            let name = text::trim(string(&assignment["name"]));
            let label = if name.is_empty() {
                format!("assignment {}", index + 1)
            } else {
                name.to_owned()
            };
            if name.is_empty() {
                errors.push(format!("{label}: name is required"));
            }
            if text::trim(string(&assignment["prompt"])).is_empty() {
                errors.push(format!("{label}: prompt is required"));
            }
            if !seen.insert(name_key(name)) && !name.is_empty() {
                errors.push(format!("{label}: duplicate name in this call"));
            }
            let existing = if name.is_empty() {
                None
            } else {
                find(&children, name).cloned()
            };
            let profile = string(&assignment["profile"]);
            let mut unfinished = None;
            let current = match &existing {
                Some(child) => self.child_profile(child).await.map_err(failed)?,
                None => None,
            };
            let wanted = match (&existing, &current) {
                (Some(_), Some(current)) if !profile.is_empty() && profile != current => {
                    errors.push(format!(
                        "{label}: is a {current} sub-agent; profile {profile} does not match"
                    ));
                    None
                }
                (Some(child), _) => {
                    if self.is_blank(&child.id).await.map_err(failed)? {
                        unfinished = current
                            .clone()
                            .or_else(|| (!profile.is_empty()).then(|| profile.to_owned()));
                    }
                    unfinished.clone()
                }
                (None, _) if profile.is_empty() => {
                    let usable = if usable.is_empty() {
                        "none".to_owned()
                    } else {
                        usable.join(", ")
                    };
                    errors.push(format!(
                        "{label}: profile is required for a new sub-agent (usable: {usable})"
                    ));
                    None
                }
                (None, _) => Some(profile.to_owned()),
            };
            if let Some(wanted) = wanted
                && !resolved.contains_key(&wanted)
            {
                match delegation.resolve_profile(parent_id, &wanted).await {
                    Ok(profile) => {
                        resolved.insert(wanted, profile);
                    }
                    Err(error) => errors.push(format!("{label}: {}", error.message)),
                }
            }
            plan.push(Planned {
                assignment: assignment.clone(),
                existing,
                unfinished,
            });
        }
        if errors.is_empty() {
            return Ok((plan, resolved));
        }
        let listed: Vec<String> = errors.iter().map(|line| format!("- {line}")).collect();
        let rejected: Vec<Value> = assignments
            .iter()
            .map(|assignment| {
                let mut detail = Map::new();
                detail.insert("name".into(), string(&assignment["name"]).into());
                if !string(&assignment["profile"]).is_empty() {
                    detail.insert("profile".into(), assignment["profile"].clone());
                }
                detail.insert("disposition".into(), "rejected".into());
                detail.insert("reason".into(), errors.join("; ").into());
                detail.into()
            })
            .collect();
        Err(PortError {
            details: Some(json!({ "assignments": rejected })),
            ..PortError::new(format!(
                "subagent_prompt rejected; nothing was created or queued:\n{}",
                listed.join("\n")
            ))
        })
    }

    /// Creates or follows up one sub-agent. Returns its detail and result line.
    async fn assign(
        &self,
        call: &ToolCall,
        project_id: &str,
        context: &str,
        entry: &Planned,
        resolved: &HashMap<String, ResolvedProfile>,
    ) -> std::result::Result<(Value, String), PortError> {
        let parent_id = &call.conversation_id;
        let name = string(&entry.assignment["name"]);
        let prompt = string(&entry.assignment["prompt"]);
        let message = if context.is_empty() {
            prompt.to_owned()
        } else {
            format!("{context}\n\n{prompt}")
        };
        let submit = |child_id: &str| -> Result<InputSubmitParams> {
            Ok(serde_json::from_value(json!({
                "conversationId": child_id,
                "inputId": self.new_id("input"),
                "source": "parent_conversation",
                "senderConversationId": parent_id,
                "text": message,
                "wakeWhenIdle": true,
            }))?)
        };
        let resolved_profile = |name: &str| {
            resolved
                .get(name)
                .ok_or_else(|| PortError::new(format!("Unknown profile: {name}")))
        };
        if let Some(existing) = &entry.existing {
            if let Some(unfinished) = &entry.unfinished
                && self.is_blank(&existing.id).await.map_err(failed)?
            {
                let creation = CreateConversation {
                    id: Some(existing.id.clone()),
                    project_id: project_id.to_owned(),
                    parent_conversation_id: Some(parent_id.clone()),
                    parent_tool_call_id: existing.parent_tool_call_id.clone(),
                    title: Some(existing.title.clone()),
                    application: Some(resolved_profile(unfinished)?.application.clone()),
                    ..CreateConversation::default()
                };
                self.ports()
                    .configuration
                    .initialize_conversation(&existing.id, &creation)
                    .await?;
            }
            let state = state_of(existing);
            self.submit_input(submit(&existing.id).map_err(failed)?)
                .await
                .map_err(failed)?;
            if existing.paused {
                self.resume(&existing.id).await.map_err(failed)?;
            }
            let profile = self.child_profile(existing).await.map_err(failed)?;
            let mut detail = Map::new();
            detail.insert("name".into(), name.into());
            if let Some(profile) = &profile {
                detail.insert("profile".into(), profile.clone().into());
            }
            detail.insert("disposition".into(), "follow_up".into());
            detail.insert("agentId".into(), existing.id.clone().into());
            let line = format!(
                "{name} ({}): follow-up queued ({})",
                profile.as_deref().unwrap_or("unknown"),
                if existing.paused { "resumed" } else { state }
            );
            return Ok((detail.into(), line));
        }
        let profile = resolved_profile(string(&entry.assignment["profile"]))?;
        let creation = CreateConversation {
            project_id: project_id.to_owned(),
            parent_conversation_id: Some(parent_id.clone()),
            parent_tool_call_id: Some(call.id.clone()),
            title: Some(text::trim(name).to_owned()),
            application: Some(profile.application.clone()),
            ..CreateConversation::default()
        };
        // Boxed: creating a conversation is reached from a tool call of another one.
        let child = Box::pin(self.create_conversation(creation))
            .await
            .map_err(failed)?;
        self.submit_input(submit(&child.conversation.id).map_err(failed)?)
            .await
            .map_err(failed)?;
        let detail = json!({
            "name": name,
            "profile": profile.name,
            "disposition": "created",
            "agentId": child.conversation.id,
        });
        Ok((detail, format!("{name} ({}): created", profile.name)))
    }

    async fn child_status(&self, child: &ConversationSummary) -> Result<status::ChildStatus> {
        let context = self.context_usage(&child.id).await?;
        let key = child.id.clone();
        let (background, latest) = self
            .read_db(move |db| {
                let latest = report::recent(db, &key)?.into_iter().next();
                Ok((
                    running_commands(db, &key)?,
                    latest.map(|event| event.created_at),
                ))
            })
            .await?;
        let state = state_of(child);
        let running_since = if state == "running" {
            self.running_since(&child.id).await?
        } else {
            None
        };
        Ok(status::ChildStatus {
            name: child.title.clone(),
            profile: self.child_profile(child).await?,
            // As in the reference, whose snapshot configuration has no model.
            model: "unknown".into(),
            state,
            background,
            context,
            last_activity_at: latest,
            running_since,
        })
    }

    pub(crate) async fn subagent_status(
        &self,
        call: &ToolCall,
    ) -> std::result::Result<Value, PortError> {
        let parent_id = &call.conversation_id;
        let name = text::trim(call.arguments.get("name").map(string).unwrap_or_default());
        let now = self.now_ms();
        let children = self.children_of(parent_id).await.map_err(failed)?;
        let mut agents = Vec::new();
        let detail = |child: &ConversationSummary, info: &status::ChildStatus| {
            let mut detail = Map::new();
            detail.insert("name".into(), info.name.clone().into());
            detail.insert("agentId".into(), child.id.clone().into());
            if let Some(profile) = &info.profile {
                detail.insert("profile".into(), profile.clone().into());
            }
            detail.insert("state".into(), info.state.into());
            if let Some(percent) = info.context.percent {
                // Rounded already; a whole number, as JavaScript prints it.
                detail.insert(
                    "contextPercent".into(),
                    (percent.clamp(0.0, 100.0) as u64).into(),
                );
            }
            if let Some(at) = &info.last_activity_at {
                detail.insert("lastActivityAt".into(), at.clone().into());
            }
            Value::Object(detail)
        };
        let content = if name.is_empty() {
            let mut infos = Vec::new();
            for child in &children {
                let info = self.child_status(child).await.map_err(failed)?;
                agents.push(detail(child, &info));
                infos.push(info);
            }
            status::status_list(infos, now)
        } else {
            let child = find(&children, name)
                .ok_or_else(|| PortError::new(format!("Unknown sub-agent: {name}")))?;
            let info = self.child_status(child).await.map_err(failed)?;
            agents.push(detail(child, &info));
            let key = child.id.clone();
            let engine = self.clone();
            let (response, failure, activity) = self
                .read_db(move |db| {
                    let recent = report::recent(db, &key)?;
                    let last = recent.iter().find_map(|event| {
                        let (transition, execution) = event.execution_state()?;
                        matches!(
                            transition,
                            "completed" | "failed" | "cancelled" | "interrupted"
                        )
                        .then_some((event, execution))
                    });
                    let mut response = String::new();
                    let mut failure = None;
                    if let Some((event, execution)) = last {
                        let text = report::final_text(db, &key, execution, event.sequence)?;
                        response = engine.inline_report(&key, execution, &text)?;
                        failure = event.payload["failure"]["message"]
                            .as_str()
                            .map(str::to_owned);
                    }
                    let open: Vec<ToolCall> = store::tool_calls::list(db, &key)?
                        .into_iter()
                        .filter(|row| row.origin == ToolCallOrigin::Model)
                        .collect();
                    let oldest_first: Vec<_> = recent.into_iter().rev().collect();
                    Ok((
                        response,
                        failure,
                        status::recent_activity(&oldest_first, &open, now),
                    ))
                })
                .await
                .map_err(failed)?;
            status::named_status(&info, &response, failure.as_deref(), activity, now)
        };
        Ok(json!({ "content": content, "details": { "agents": agents } }))
    }

    pub(crate) async fn subagent_stop(
        &self,
        call: &ToolCall,
    ) -> std::result::Result<Value, PortError> {
        let names: Vec<&str> = call
            .arguments
            .get("names")
            .and_then(Value::as_array)
            .map(|names| names.iter().map(string).collect())
            .unwrap_or_default();
        if names.is_empty() {
            return Err(PortError::new("names is required"));
        }
        let mut lines = Vec::new();
        let mut results = Vec::new();
        for name in names {
            let children = self
                .children_of(&call.conversation_id)
                .await
                .map_err(failed)?;
            let Some(child) = find(&children, name) else {
                results.push(json!({ "name": name, "outcome": "not_found" }));
                lines.push(format!("{name}: not found"));
                continue;
            };
            let state = state_of(child);
            if matches!(state, "idle" | "stopped")
                && !self.has_running_command(&child.id).await.map_err(failed)?
            {
                results.push(json!({ "name": name, "outcome": "already_idle" }));
                lines.push(format!("{}: nothing to stop ({state})", child.title));
                continue;
            }
            let started = if child.status == ConversationStatus::Running {
                self.running_since(&child.id).await.map_err(failed)?
            } else {
                None
            };
            let run_ms = started.map(|at| (self.now_ms() - millis(&at)).max(0));
            self.live().stopped_by_tool.insert(child.id.clone());
            // Boxed: stopping reaches tool settlement again.
            let stopped = Box::pin(self.stop(&child.id)).await;
            self.live().stopped_by_tool.remove(&child.id);
            let mut result = Map::new();
            result.insert("name".into(), name.into());
            let outcome = if stopped.is_ok() { "stopped" } else { "failed" };
            result.insert("outcome".into(), outcome.into());
            if let Some(run_ms) = run_ms {
                result.insert("runMs".into(), run_ms.into());
            }
            match stopped {
                Ok(()) => lines.push(format!("{}: stopped", child.title)),
                Err(error) => {
                    result.insert("reason".into(), error.message.clone().into());
                    lines.push(format!(
                        "{}: failed to stop: {}",
                        child.title, error.message
                    ));
                }
            }
            results.push(Value::Object(result));
        }
        Ok(json!({ "content": lines.join("\n"), "details": { "results": results } }))
    }
}
