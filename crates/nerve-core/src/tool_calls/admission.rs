//! A call's worker: checks, host preparation, permission admission and dispatch.

use super::core_tools::CoreOutcome;
use super::{is_unadvertised, not_offered};
use crate::change::Change;
use crate::engine::Engine;
use crate::error::{Error, Result};
use crate::live::Cancel;
use crate::ports::{
    Admission, AdmissionDecision, AdmissionInput, Dispatch, HostCall, PortError, Prepared,
    ProgressSink, ToolOutcome,
};
use crate::store;
use nerve_contracts::{
    ConversationConfig, LiveDelta, SupervisionDecision, ToolCall, ToolCallOrigin, ToolCallState,
    ToolProgress,
};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const ARGUMENTS_MARKER: &str = "\n\nReceived arguments:\n";

pub(super) struct Failure {
    message: String,
    details: Option<Value>,
    /// The work confirmed that it stopped.
    cancelled: bool,
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Failure {
            message: error.message,
            details: None,
            cancelled: false,
        }
    }
}

impl From<PortError> for Failure {
    fn from(error: PortError) -> Self {
        Failure {
            message: error.message,
            details: error.details,
            cancelled: error.cancelled,
        }
    }
}

enum Step {
    Again,
    /// Allowed, but the conversation already runs as many tools as it may.
    Wait,
    Done,
    Deny(Box<ToolCall>, String),
    Check(Box<ToolCall>, Box<dyn Admission>, Box<AdmissionDecision>),
}

enum Confirmation {
    Stopped,
    /// The policy changed: admit again.
    Changed,
    Dispatch {
        approved_by_user: bool,
    },
}

enum Execution {
    Core,
    Host(Box<dyn Dispatch>),
}

impl Engine {
    /// Where a call runs: the project directory and the configuration.
    pub(crate) async fn call_context(
        &self,
        conversation_id: &str,
    ) -> Result<(String, ConversationConfig)> {
        let key = conversation_id.to_owned();
        let found = self
            .read_db(move |db| {
                let conversation = store::conversations::get(db, &key)?;
                let context = store::conversations::context(db, &key)?;
                let project = match &conversation {
                    Some(conversation) => store::projects::get(db, &conversation.project_id)?,
                    None => None,
                };
                Ok(project.zip(context))
            })
            .await?;
        let (project, context) =
            found.ok_or_else(|| Error::not_found("Conversation context not found"))?;
        let config = self.ports().configuration.resolve_config(context).await?;
        Ok((project.directory, config))
    }

    pub(super) async fn process_call(&self, id: &str, cancel: &Cancel) {
        let key = id.to_owned();
        let call = self
            .unit(move |unit| {
                let call = store::tool_calls::get(unit.db, &key)?;
                if let Some(call) = &call {
                    unit.emit_tool_call(call)?;
                }
                Ok(call)
            })
            .await;
        let mut call = match call {
            Ok(Some(call)) => call,
            Ok(None) => return,
            Err(error) => {
                tracing::error!(tool_call_id = id, %error, "could not read a tool call");
                return;
            }
        };
        if !matches!(
            call.state,
            ToolCallState::Supervising | ToolCallState::Ready
        ) {
            return;
        }
        if let Err(failure) = self.execute_call(&mut call, cancel).await
            && let Err(error) = self.fail_call(&call, cancel, failure).await
        {
            tracing::error!(tool_call_id = id, %error, "could not settle a failed tool call");
        }
    }

    async fn fail_call(&self, call: &ToolCall, cancel: &Cancel, failure: Failure) -> Result<()> {
        if self.call_stopping(&call.id) {
            return Ok(());
        }
        let Some(current) = self.call(&call.id).await? else {
            return Ok(());
        };
        if call.execution_claim.is_some() && !self.holds_claim(call).await? {
            return Ok(());
        }
        let outcome = match (cancel.is_cancelled(), failure.cancelled) {
            (false, _) => "failed",
            (true, true) => "cancelled",
            (true, false) => "indeterminate",
        };
        let mut result = json!({ "content": failure.message });
        if let Some(details) = failure.details {
            result["details"] = details;
        }
        let claim = current.execution_claim.clone();
        self.settle(&current, outcome, result, claim).await
    }

    async fn holds_claim(&self, call: &ToolCall) -> Result<bool> {
        if self.call_stopping(&call.id) {
            return Ok(false);
        }
        Ok(self.call(&call.id).await?.is_some_and(|current| {
            current.state == ToolCallState::Running
                && current.execution_claim == call.execution_claim
        }))
    }

    async fn settle_content(
        &self,
        call: &ToolCall,
        outcome: &'static str,
        content: String,
    ) -> Result<()> {
        self.settle(call, outcome, json!({ "content": content }), None)
            .await
    }

    /// The model-facing reason when the provider's argument text did not parse.
    async fn unparsable_arguments(&self, call: &ToolCall) -> Result<Option<String>> {
        if call.origin != ToolCallOrigin::Model {
            return Ok(None);
        }
        let (Some(source), Some(index)) = (call.assistant_event_id.clone(), call.content_index)
        else {
            return Ok(None);
        };
        let event = self
            .read_db(move |db| store::events::get(db, &source))
            .await?;
        let Some(error) = event
            .as_ref()
            .and_then(|event| event.payload["content"][index as usize]["argumentsError"].as_str())
        else {
            return Ok(None);
        };
        let (message, bytes) = match error.split_once(ARGUMENTS_MARKER) {
            Some((message, received)) => (message, received.len()),
            None => (error, 0),
        };
        Ok(Some(format!(
            "The tool arguments could not be parsed ({bytes} bytes received): {message}"
        )))
    }

    fn progress_sink(&self, call: &ToolCall, cancel: &Cancel) -> ProgressSink {
        let settled = Arc::new(AtomicBool::new(false));
        self.live()
            .progress
            .insert(call.id.clone(), settled.clone());
        let engine = self.clone();
        let cancel = cancel.clone();
        let conversation_id = call.conversation_id.clone();
        let tool_call_id = call.id.clone();
        Arc::new(move |update: ToolProgress| {
            if !settled.load(Ordering::Acquire)
                && !cancel.is_cancelled()
                && !engine.call_stopping(&tool_call_id)
            {
                engine.publish_committed(
                    vec![Change::Live {
                        conversation_id: conversation_id.clone(),
                        delta: LiveDelta::ToolProgress {
                            tool_call_id: tool_call_id.clone(),
                            update,
                        },
                    }],
                    &Default::default(),
                );
            }
        })
    }

    async fn execute_call(&self, call: &mut ToolCall, cancel: &Cancel) -> Result<(), Failure> {
        let ports = self.ports();
        let id = call.id.clone();
        let conversation_id = call.conversation_id.clone();
        let child = self
            .read_db(move |db| store::conversations::parent_id(db, &conversation_id))
            .await?
            .is_some();
        let tool = call.tool_name.clone();
        if child && (tool == "ask_user" || tool == "plan_present" || tool.starts_with("subagent_"))
        {
            let reason =
                "Child agents cannot ask users, present plans, or delegate/manage sub-agents.";
            let mut denied = call.clone();
            denied.supervision = serde_json::from_value(json!({
                "decision": "deny",
                "reason": reason,
                "suggestedRules": [],
                "authority": { "role": "child" },
            }))
            .map_err(Error::from)?;
            *call = self
                .unit(move |unit| {
                    unit.update_call(&mut denied)?;
                    Ok(denied)
                })
                .await?;
            return Ok(self.settle_content(call, "denied", reason.into()).await?);
        }
        // Advertising is not authorization: a model can name a tool it was not offered.
        if is_unadvertised(call) {
            return Ok(self
                .settle_content(call, "failed", not_offered(&tool))
                .await?);
        }
        let (project_dir, config) = self.call_context(&call.conversation_id).await?;
        let mut invalid = self.unparsable_arguments(call).await?;
        // `bash` is exempt: its effective schema depends on settings; the host checks it.
        if invalid.is_none() && call.origin == ToolCallOrigin::Model && tool != "bash" {
            invalid = ports
                .catalog
                .argument_errors(&tool, &call.arguments, Some(&project_dir))
                .await;
        }
        if let Some(invalid) = invalid {
            return Ok(self.settle_content(call, "failed", invalid).await?);
        }
        let working_directory = config.working_directory.clone();
        let capture_id = self.live().captures.get(&id).cloned();
        let args = Value::Object(call.arguments.clone());
        let (args, cwd, target, execution) = if super::CORE_TOOLS.contains(&tool.as_str()) {
            let target = json!({ "kind": "core", "toolName": tool, "cwd": working_directory });
            (args, working_directory.clone(), target, Execution::Core)
        } else {
            let artifact_dir = self
                .asset_directory(&format!(
                    "conversations/{}/tool-calls/{id}/files",
                    call.conversation_id
                ))
                .await?;
            let host_call = HostCall {
                tool_call_id: id.clone(),
                conversation_id: call.conversation_id.clone(),
                origin: call.origin,
                tool_name: tool.clone(),
                project_dir: project_dir.clone(),
                args,
                cwd: working_directory.clone(),
                cancel: cancel.token.clone(),
                progress: self.progress_sink(call, cancel),
                artifact_dir,
                conversation_dir: self
                    .asset_path(&format!("conversations/{}", call.conversation_id))?,
                capture_id: capture_id.clone(),
            };
            match ports.host.prepare(host_call).await? {
                Prepared::Ready {
                    args,
                    cwd,
                    target,
                    dispatch,
                } => (args, cwd, target, Execution::Host(dispatch)),
                Prepared::Blocked(request) => {
                    if !cancel.is_cancelled() {
                        let request = serde_json::to_value(request).map_err(Error::from)?;
                        self.await_input(
                            &id,
                            json!({ "kind": "configuration_blocked", "request": request }),
                        )
                        .await?;
                    }
                    return Ok(());
                }
            }
        };
        // Core tools and the user's own commands do not count. Without a free slot the call
        // is still checked first, so that an approval is asked for at once.
        let limited =
            matches!(execution, Execution::Host(_)) && call.origin != ToolCallOrigin::User;
        let slots = self.tool_slots(&call.conversation_id);
        let mut slot = None;
        if limited {
            slot = slots.clone().try_acquire_owned().ok();
        }
        let approved_by_user = loop {
            let admission = ports
                .permissions
                .prepare_admission(AdmissionInput {
                    tool_call_id: id.clone(),
                    conversation_id: call.conversation_id.clone(),
                    project_dir: project_dir.clone(),
                    tool_name: tool.clone(),
                    origin: call.origin,
                    args: args.clone(),
                    cwd: cwd.clone(),
                    target: target.clone(),
                    capture_id: capture_id.clone(),
                })
                .await?;
            if cancel.is_cancelled() || self.call_stopping(&id) {
                return Ok(());
            }
            let may_run = !limited || slot.is_some();
            match self.admit(&id, cancel, admission, may_run).await? {
                Step::Again => {}
                // The policy may change meanwhile: admit again with the slot.
                Step::Wait => {
                    slot = tokio::select! {
                        biased;
                        () = cancel.token.cancelled() => return Ok(()),
                        slot = slots.clone().acquire_owned() => slot.ok(),
                    };
                }
                Step::Done => return Ok(()),
                Step::Deny(denied, reason) => {
                    *call = *denied;
                    return Ok(self.settle_content(call, "denied", reason).await?);
                }
                Step::Check(claimed, admission, decision) => {
                    *call = *claimed;
                    // Publication may have changed the policy: check again, then dispatch.
                    match self.confirm(call, cancel, admission, *decision).await? {
                        Confirmation::Dispatch { approved_by_user } => break approved_by_user,
                        Confirmation::Changed => call.execution_claim = None,
                        Confirmation::Stopped => return Ok(()),
                    }
                }
            }
        };
        let outcome = match execution {
            Execution::Core => match self.run_core_tool(call, cancel).await? {
                CoreOutcome::Completed(result) => ToolOutcome::Completed { result },
                CoreOutcome::Awaiting(interaction) => {
                    if !cancel.is_cancelled() && self.holds_claim(call).await? {
                        self.await_input(&id, interaction).await?;
                    }
                    return Ok(());
                }
            },
            Execution::Host(dispatch) => dispatch.run(approved_by_user).await?,
        };
        if cancel.is_cancelled() || !self.holds_claim(call).await? {
            if let ToolOutcome::Backgrounded { process, .. } = outcome {
                process.cancel().await?;
            }
            return Ok(());
        }
        let result = match outcome {
            ToolOutcome::Completed { result } => result,
            ToolOutcome::Backgrounded { process, result } => {
                let promoted = self
                    .promote(call, &working_directory, process.clone(), result)
                    .await;
                let lost = cancel.is_cancelled() || !self.holds_claim(call).await?;
                if lost {
                    process.cancel().await?;
                }
                let promoted = promoted?;
                if lost {
                    return Ok(());
                }
                promoted
            }
        };
        let claim = call.execution_claim.clone();
        Ok(self.settle(call, "completed", result, claim).await?)
    }

    async fn await_input(&self, id: &str, interaction: Value) -> Result<()> {
        let interaction = serde_json::from_value(interaction)?;
        let id = id.to_owned();
        self.unit(move |unit| {
            let Some(mut call) = store::tool_calls::get(unit.db, &id)? else {
                return Ok(());
            };
            call.state = ToolCallState::AwaitingInput;
            call.execution_claim = None;
            call.interaction = Some(interaction);
            unit.update_call(&mut call)
        })
        .await
    }

    /// Applies the decision to the row in one step with reading it.
    async fn admit(
        &self,
        id: &str,
        cancel: &Cancel,
        admission: Box<dyn Admission>,
        may_run: bool,
    ) -> Result<Step> {
        let id = id.to_owned();
        let cancel = cancel.clone();
        self.unit(move |unit| {
            let Some(mut call) = store::tool_calls::get(unit.db, &id)? else {
                return Ok(Step::Done);
            };
            if cancel.is_cancelled() || unit.engine.call_stopping(&id) {
                return Ok(Step::Done);
            }
            let decision = admission.check();
            let (supervision, evidence) = match &decision {
                AdmissionDecision::Stale => return Ok(Step::Again),
                AdmissionDecision::Blocked(request) => {
                    let request = serde_json::to_value(request)?;
                    let key = id.clone();
                    unit.memory(move |live| {
                        live.presented.remove(&key);
                    });
                    call.state = ToolCallState::AwaitingInput;
                    call.execution_claim = None;
                    call.interaction = Some(serde_json::from_value(
                        json!({ "kind": "configuration_blocked", "request": request }),
                    )?);
                    unit.update_call(&mut call)?;
                    return Ok(Step::Done);
                }
                AdmissionDecision::Policy {
                    supervision,
                    evidence,
                } => (supervision, evidence),
            };
            let approved = call
                .supervision
                .as_ref()
                .and_then(|current| current.approval.clone())
                .filter(|approved| *approved == evidence.binding);
            let granted = approved.is_some();
            let mut supervision = (**supervision).clone();
            supervision.approval = approved;
            let verdict = supervision.decision;
            let reason = supervision.reason.clone();
            let rules = supervision.suggested_rules.clone();
            call.supervision = Some(supervision);
            unit.update_call(&mut call)?;
            if verdict == SupervisionDecision::Deny {
                let key = id.clone();
                unit.memory(move |live| {
                    live.presented.remove(&key);
                });
                let reason =
                    reason.unwrap_or_else(|| "Denied by current permission policy.".into());
                return Ok(Step::Deny(Box::new(call), reason));
            }
            if verdict == SupervisionDecision::Approval && !granted {
                let key = id.clone();
                let binding = evidence.binding.clone();
                unit.memory(move |live| {
                    live.presented.insert(key, binding);
                });
                call.state = ToolCallState::AwaitingApproval;
                call.execution_claim = None;
                call.interaction = Some(serde_json::from_value(json!({
                    "kind": "approval",
                    "request": {
                        "reason": reason.unwrap_or_else(|| "Approval required".into()),
                        "suggestedRules": rules,
                    },
                }))?);
                unit.update_call(&mut call)?;
                return Ok(Step::Done);
            }
            if !may_run {
                return Ok(Step::Wait);
            }
            call.state = ToolCallState::Running;
            // The durable resolution receipt stays for settlement and readmission.
            call.execution_claim = Some(unit.engine.new_id("tool"));
            unit.update_call(&mut call)?;
            Ok(Step::Check(Box::new(call), admission, Box::new(decision)))
        })
        .await
    }

    async fn confirm(
        &self,
        call: &ToolCall,
        cancel: &Cancel,
        admission: Box<dyn Admission>,
        decision: AdmissionDecision,
    ) -> Result<Confirmation> {
        let id = call.id.clone();
        let cancel = cancel.clone();
        self.unit(move |unit| {
            if cancel.is_cancelled() || unit.engine.call_stopping(&id) {
                return Ok(Confirmation::Stopped);
            }
            let Some(mut call) = store::tool_calls::get(unit.db, &id)? else {
                return Ok(Confirmation::Stopped);
            };
            let unchanged = matches!(
                (admission.check(), &decision),
                (
                    AdmissionDecision::Policy { supervision: now, evidence: current },
                    AdmissionDecision::Policy { supervision, evidence },
                ) if now.decision == supervision.decision && current.binding == evidence.binding
            );
            if !unchanged {
                call.state = ToolCallState::Ready;
                call.execution_claim = None;
                unit.update_call(&mut call)?;
                return Ok(Confirmation::Changed);
            }
            let approved_by_user = call.supervision.as_ref().is_some_and(|supervision| {
                supervision.decision == SupervisionDecision::Approval
                    && supervision.approval.is_some()
            });
            let started = call.updated_at.clone();
            unit.memory(move |live| {
                live.presented.remove(&id);
                live.started.insert(id, started);
            });
            Ok(Confirmation::Dispatch { approved_by_user })
        })
        .await
    }
}
