//! Answers of the user to a waiting call: approvals, questions, plan reviews and blocked
//! configuration.

use super::core_tools::CoreResolution;
use crate::engine::Engine;
use crate::error::{Error, Result};
use crate::live::{Cancel, Resolution};
use crate::ports::AddRule;
use crate::store;
use nerve_compat::json as js;
use nerve_contracts::{
    InteractionResolveParams, InteractionResolveResult, ToolCall, ToolCallState,
};
use serde_json::{Value, json};
use tokio::sync::watch;

/// What an answer leads to.
enum Outcome {
    Settle(&'static str, Value),
    /// Ready again with this row, and the worker restarts.
    Retry(Box<ToolCall>),
    /// Back to waiting with a refreshed interaction and no recorded resolution.
    Reopen(Value, Box<InteractionResolveResult>),
    /// A profile transition; settles the call only when it was applied.
    Transition(Box<InteractionResolveResult>, bool, Value),
}

fn resolved() -> Result<InteractionResolveResult> {
    Ok(serde_json::from_value(json!({ "status": "resolved" }))?)
}

fn content(status: &'static str, content: &str) -> Outcome {
    Outcome::Settle(status, json!({ "content": content }))
}

/// Maps a profile transition; a refresh reopens the review.
fn transition_outcome(call: &ToolCall, resolution: CoreResolution) -> Result<Outcome> {
    let CoreResolution::Transition { transition, result } = resolution else {
        return Err(Error::conflict("Expected profile transition result"));
    };
    let interaction = serde_json::to_value(&call.interaction)?;
    let applied = transition["status"] == "applied";
    if transition["status"] == "refresh_required" && interaction["kind"] == "plan_review" {
        let mut request = interaction["request"].clone();
        let preview = &transition["preview"];
        if preview.is_object() {
            for key in ["targetProfile", "expectedRevision", "expectedDigest"] {
                request[key] = preview[key].clone();
            }
        }
        return Ok(Outcome::Reopen(
            json!({ "kind": "plan_review", "request": request }),
            Box::new(serde_json::from_value(transition)?),
        ));
    }
    Ok(Outcome::Transition(
        Box::new(serde_json::from_value(transition)?),
        applied,
        result,
    ))
}

impl Engine {
    /// Re-enters accepted plan approvals whose profile change did not finish; called after
    /// the configuration changed.
    pub async fn reconcile_plan_reviews(&self, conversation_id: Option<&str>) -> Result<()> {
        for call in self.read_db(store::tool_calls::list_all).await? {
            if conversation_id.is_some_and(|id| id != call.conversation_id) {
                continue;
            }
            let interaction = serde_json::to_value(&call.interaction)?;
            if interaction["kind"] != "plan_review"
                || interaction["resolution"]["decision"] != "approve"
                || !interaction["resolutionRequestId"].is_string()
            {
                continue;
            }
            let params = serde_json::from_value(serde_json::json!({
                "toolCallId": call.id,
                "resolutionRequestId": interaction["resolutionRequestId"],
                "resolution": interaction["resolution"],
            }))?;
            self.resolve_interaction(params).await?;
        }
        Ok(())
    }

    /// Identical requests in flight share one resolution; another one waits for it.
    pub async fn tool_call(&self, id: &str) -> Result<Option<ToolCall>> {
        self.call(id).await
    }

    pub async fn resolve_interaction(
        &self,
        input: InteractionResolveParams,
    ) -> Result<InteractionResolveResult> {
        let conversation_id = self
            .call(&input.tool_call_id)
            .await?
            .map(|call| call.conversation_id);
        let result = self.join_resolution(input).await?;
        let status = serde_json::to_value(&result)?["status"].clone();
        if let Some(id) = conversation_id
            && (status == "applied" || status == "resolved")
        {
            self.unit(move |unit| unit.wake(&id)).await?;
        }
        Ok(result)
    }

    async fn join_resolution(
        &self,
        input: InteractionResolveParams,
    ) -> Result<InteractionResolveResult> {
        let request = js::stringify(&(&input.resolution_request_id, &input.resolution))?;
        let id = input.tool_call_id.clone();
        loop {
            let (sender, mut receiver, mine) = {
                let mut live = self.live();
                match live.resolutions.get(&id) {
                    Some(active) => (None, active.result.clone(), active.request == request),
                    None => {
                        let (sender, receiver) = watch::channel(None);
                        live.resolutions.insert(
                            id.clone(),
                            Resolution {
                                request: request.clone(),
                                result: receiver.clone(),
                            },
                        );
                        (Some(sender), receiver, true)
                    }
                }
            };
            if let Some(sender) = sender {
                let engine = self.clone();
                let input = input.clone();
                let key = id.clone();
                // Neither is waited for at shutdown: either may wait for a tool.
                self.spawn_untracked(async move {
                    let result = engine.resolve(input).await;
                    engine.live().resolutions.remove(&key);
                    let _ = sender.send(Some(result));
                });
            }
            let result = receiver
                .wait_for(Option::is_some)
                .await
                .map_err(|_| Error::internal("The interaction was abandoned"))?
                .clone();
            if mine && let Some(result) = result {
                return result;
            }
        }
    }

    /// Replay, one handler, record, apply, act on the outcome.
    async fn resolve(&self, input: InteractionResolveParams) -> Result<InteractionResolveResult> {
        let id = input.tool_call_id;
        let request_id = input.resolution_request_id;
        let resolution = serde_json::to_value(&input.resolution)?;
        if self.call_stopping(&id) {
            return resolved();
        }
        let Some(mut call) = self.call(&id).await? else {
            let key = id.clone();
            let event = self
                .read_db(move |db| store::events::find_tool_response(db, &key))
                .await?
                .ok_or_else(|| Error::not_found(format!("Tool call not found: {id}")))?;
            let replay = event.text("resolutionRequestId") == Some(&request_id)
                && js::stringify(&event.payload["interactionResolution"])?
                    == js::stringify(&resolution)?;
            return if replay {
                resolved()
            } else {
                Err(Error::conflict(
                    "Tool call already settled with another resolution",
                ))
            };
        };
        let interaction = serde_json::to_value(&call.interaction)?;
        if interaction["kind"] != resolution["kind"] {
            return Err(Error::conflict(
                "Resolution does not match the pending interaction",
            ));
        }
        let cancellable = matches!(
            resolution["kind"].as_str(),
            Some("user_input" | "plan_review")
        );

        // An accepted plan approval is re-entered through its recovery.
        let recorded = &interaction["resolution"];
        if interaction["kind"] == "plan_review" && recorded["decision"] == "approve" {
            let again = interaction["resolutionRequestId"] == request_id.as_str()
                && js::stringify(recorded)? == js::stringify(&resolution)?;
            let cancel = self.begin_resolving(&id, cancellable);
            let reconciled = async {
                let outcome = transition_outcome(&call, self.recover_core_tool(&call).await?)?;
                let proceed = matches!(outcome, Outcome::Reopen(..)) && !again;
                let result = self.act(&call, outcome, &cancel).await?;
                Ok::<_, Error>((!proceed).then_some(result))
            }
            .await;
            self.live().resolving.remove(&id);
            if let Some(result) = reconciled? {
                return Ok(result);
            }
            match self.call(&id).await? {
                Some(current) if current.interaction.is_some() => call = current,
                _ => return resolved(),
            }
        }

        let interaction = serde_json::to_value(&call.interaction)?;
        if let Some(recorded) = interaction["resolutionRequestId"].as_str()
            && (recorded != request_id
                || js::stringify(&interaction["resolution"])? != js::stringify(&resolution)?)
        {
            return Err(Error::conflict("Interaction already resolved"));
        }
        if !matches!(
            call.state,
            ToolCallState::AwaitingInput | ToolCallState::AwaitingApproval
        ) {
            return resolved();
        }
        if resolution["kind"] == "approval"
            && resolution["persistScope"].is_string()
            && call
                .supervision
                .as_ref()
                .is_none_or(|supervision| supervision.suggested_rules.is_empty())
        {
            return Err(Error::conflict("No suggested permission rule to persist"));
        }
        let presented = self.live().presented.get(&id).cloned();
        // Record before applying: idempotent retries rely on the stored resolution.
        let mut recorded = interaction;
        recorded["resolution"] = resolution.clone();
        recorded["resolutionRequestId"] = request_id.into();
        call.interaction = Some(serde_json::from_value(recorded)?);
        let call = self
            .unit(move |unit| {
                unit.update_call(&mut call)?;
                Ok(call)
            })
            .await?;
        let cancel = self.begin_resolving(&id, cancellable);
        let result = self.apply(&call, &resolution, presented, &cancel).await;
        self.live().resolving.remove(&id);
        result
    }

    fn begin_resolving(&self, id: &str, cancellable: bool) -> Cancel {
        let cancel = Cancel::default();
        if cancellable {
            self.live().resolving.insert(id.to_owned(), cancel.clone());
        }
        cancel
    }

    async fn apply(
        &self,
        call: &ToolCall,
        resolution: &Value,
        presented: Option<nerve_contracts::ToolApprovalBinding>,
        cancel: &Cancel,
    ) -> Result<InteractionResolveResult> {
        let attempt = async {
            let outcome = self.outcome_of(call, resolution, presented).await?;
            self.act(call, outcome, cancel).await
        }
        .await;
        let Err(error) = attempt else {
            return attempt;
        };
        match resolution["kind"].as_str() {
            Some("user_input") => {
                let failed = content("failed", &error.message);
                self.act(call, failed, cancel).await
            }
            // Reopen promptly so the review stays actionable after a failed save.
            Some("plan_review") if resolution["decision"] == "approve" => {
                let reopened = async {
                    let recovery = self.recover_core_tool(call).await?;
                    transition_outcome(call, recovery)
                }
                .await;
                if let Ok(outcome @ Outcome::Reopen(..)) = reopened {
                    self.act(call, outcome, cancel).await?;
                }
                Err(error)
            }
            _ => Err(error),
        }
    }

    async fn outcome_of(
        &self,
        call: &ToolCall,
        resolution: &Value,
        presented: Option<nerve_contracts::ToolApprovalBinding>,
    ) -> Result<Outcome> {
        match resolution["kind"].as_str() {
            Some("approval") => self.approval_outcome(call, resolution, presented).await,
            Some("configuration_blocked") => Ok(if resolution["decision"] == "cancel" {
                content(
                    "cancelled",
                    "Tool call cancelled because execution configuration is blocked.",
                )
            } else {
                let mut call = call.clone();
                call.state = ToolCallState::Ready;
                call.execution_claim = None;
                Outcome::Retry(Box::new(call))
            }),
            kind => match self.resolve_core_tool(call, resolution).await? {
                CoreResolution::Result(result) => Ok(Outcome::Settle("completed", result)),
                transition if kind == Some("plan_review") => transition_outcome(call, transition),
                CoreResolution::Transition { .. } => {
                    Err(Error::conflict("Unexpected profile transition"))
                }
            },
        }
    }

    async fn approval_outcome(
        &self,
        call: &ToolCall,
        resolution: &Value,
        presented: Option<nerve_contracts::ToolApprovalBinding>,
    ) -> Result<Outcome> {
        if resolution["decision"] == "deny" {
            return Ok(content("denied", "Approval denied."));
        }
        if let Some(scope) = resolution["persistScope"].as_str() {
            // One suggestion per operation of a quick_script; other tools have one.
            let rules = call
                .supervision
                .as_ref()
                .map(|supervision| supervision.suggested_rules.clone())
                .unwrap_or_default();
            if rules.is_empty() {
                return Err(Error::conflict("No suggested permission rule to persist"));
            }
            let (project_dir, config) = self.call_context(&call.conversation_id).await?;
            // A profile change must not move a planning approval into the coding overlay.
            let rule_set_id = call
                .supervision
                .as_ref()
                .and_then(|supervision| supervision.authority["ruleSetId"].as_str())
                .map(str::to_owned)
                .unwrap_or_else(|| config.permission_rule_set_id.clone());
            for rule in rules {
                self.ports()
                    .permissions
                    .add_rule(AddRule {
                        scope: scope.to_owned(),
                        conversation_id: call.conversation_id.clone(),
                        project_dir: project_dir.clone(),
                        rule_set_id: rule_set_id.clone(),
                        rule,
                    })
                    .await?;
            }
        }
        // After a restart there is no presentation: never invent a grant.
        let mut call = call.clone();
        call.state = ToolCallState::Ready;
        if let (Some(supervision), Some(binding)) = (&mut call.supervision, presented) {
            supervision.approval = Some(binding);
        }
        Ok(Outcome::Retry(Box::new(call)))
    }

    /// The only place that acts on an outcome.
    async fn act(
        &self,
        call: &ToolCall,
        outcome: Outcome,
        cancel: &Cancel,
    ) -> Result<InteractionResolveResult> {
        match outcome {
            Outcome::Settle(status, result) => {
                if !cancel.is_cancelled() {
                    self.settle(call, status, result, None).await?;
                }
                resolved()
            }
            Outcome::Retry(mut next) => {
                if self.call_stopping(&call.id) || self.call(&call.id).await?.is_none() {
                    return resolved();
                }
                let id = call.id.clone();
                self.unit(move |unit| unit.update_call(&mut next)).await?;
                let engine = self.clone();
                self.spawn_untracked(async move {
                    if let Err(error) = engine.start_calls(&[id]).await {
                        tracing::error!(%error, "resumed tool worker failed");
                    }
                });
                resolved()
            }
            Outcome::Reopen(interaction, result) => {
                if !cancel.is_cancelled() && self.call(&call.id).await?.is_some() {
                    let interaction = serde_json::from_value(interaction)?;
                    let id = call.id.clone();
                    self.unit(move |unit| {
                        let Some(mut call) = store::tool_calls::get(unit.db, &id)? else {
                            return Ok(());
                        };
                        call.state = ToolCallState::AwaitingInput;
                        call.interaction = Some(interaction);
                        unit.update_call(&mut call)
                    })
                    .await?;
                }
                Ok(*result)
            }
            Outcome::Transition(transition, applied, settle) => {
                if !cancel.is_cancelled() && applied && self.call(&call.id).await?.is_some() {
                    self.settle(call, "completed", settle, None).await?;
                }
                Ok(*transition)
            }
        }
    }
}
