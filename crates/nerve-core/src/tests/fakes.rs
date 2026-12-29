//! Fakes of the engine's ports and a harness over a fresh database.

use crate::ports::*;
use crate::{Change, ChangeSink, Engine, NewProject, Options, Ports};
use async_trait::async_trait;
use nerve_contracts::{
    ConfigurationBlockedRequest, ConversationConfig, ConversationSetAgentProfileResult,
    ModelSelection, ThinkingLevel,
};
use nerve_storage::db::Db;
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub fn model() -> ModelSelection {
    ModelSelection {
        provider: "fake".into(),
        model_id: "model".into(),
    }
}

fn config(conversation_id: &str, working_directory: &str) -> ConversationConfig {
    serde_json::from_value(json!({
        "conversationId": conversation_id,
        "model": model(),
        "reasoningLevel": "off",
        "systemPrompt": null,
        "instructions": null,
        "permissionRuleSetId": "coding",
        "agentProfile": "coding",
        "workingDirectory": working_directory,
    }))
    .unwrap()
}

fn thinking(level: Option<&str>) -> ThinkingLevel {
    serde_json::from_value(json!(level.unwrap_or("off"))).unwrap()
}

/// A response with the given content blocks.
pub fn response(content: Value) -> Value {
    let calls = content
        .as_array()
        .is_some_and(|blocks| blocks.iter().any(|block| block["type"] == "toolCall"));
    json!({
        "role": "assistant",
        "content": content,
        "usage": {
            "input": 1, "output": 1, "cacheRead": 0, "cacheWrite": 0, "totalTokens": 2,
            "cost": { "input": 0, "output": 0, "cacheRead": 0, "cacheWrite": 0, "total": 0 },
        },
        "stopReason": if calls { "toolUse" } else { "stop" },
        "api": "fake",
        "provider": "fake",
        "model": "model",
        "timestamp": 0,
    })
}

pub fn text(text: &str) -> Value {
    response(json!([{ "type": "text", "text": text }]))
}

pub fn tool_call(id: &str, name: &str, arguments: Value) -> Value {
    response(json!([{ "type": "toolCall", "id": id, "name": name, "arguments": arguments }]))
}

pub struct Process {
    output: std::path::PathBuf,
    exit: tokio::sync::watch::Sender<Option<i64>>,
}

#[async_trait]
impl BackgroundProcess for Process {
    fn process_ref(&self) -> &str {
        "process"
    }
    fn output_file(&self) -> &std::path::Path {
        &self.output
    }
    async fn wait(&self) -> PortResult<ProcessExit> {
        let mut exit = self.exit.subscribe();
        let code = *exit
            .wait_for(Option::is_some)
            .await
            .map_err(|_| PortError::new("lost"))?;
        Ok(ProcessExit {
            exit_code: code,
            status: ProcessEnd::Completed,
        })
    }
    async fn cancel(&self) -> PortResult<()> {
        self.exit.send_replace(Some(130));
        Ok(())
    }
}

/// What a test changes about its neighbours.
pub struct Knobs {
    /// Read when the engine is built: change them before [`Harness::restart`].
    pub limits: crate::Limits,
    /// `allow`, `approval` or `deny` per tool; `*` for all others.
    pub policy: BTreeMap<String, &'static str>,
    pub suggested_rules: Vec<Value>,
    pub deny_reason: Option<String>,
    /// The character the execution target digest repeats.
    pub target: char,
    pub blocked: bool,
    pub added_rules: Vec<AddRule>,
    /// Dispatches wait for [`Fakes::finish_executions`].
    pub hold: bool,
    pub replay_safe: bool,
    pub host_blocked: bool,
    pub tool_error: Option<PortError>,
    /// The tools and conversation folders the host prepared.
    pub prepared: Vec<(String, PathBuf)>,
    pub invalid_arguments: Option<String>,
    pub compaction_settings: Value,
    pub clearing: &'static str,
    pub context_window: u64,
    pub retry: RetryPreferences,
    /// Advances to make captures stale.
    pub generation: u64,
    pub captures: u64,
    pub released: Vec<String>,
    pub tools: Vec<&'static str>,
    pub profiles: Vec<String>,
    pub plan: PortResult<String>,
    pub plan_profile: String,
    pub preview: Value,
    pub applied: Vec<ProfileApply>,
    pub apply_result: PortResult<Value>,
    pub cleaned_sessions: Vec<String>,
    pub deleted_conversations: Vec<String>,
    pub deleted_projects: Vec<String>,
    pub unreadable: Vec<String>,
    pub remotes: Vec<String>,
    pub title_requests: Vec<TitleRequest>,
    pub creation_error: Option<String>,
    /// The request capture each plan profile was asked for.
    pub plan_captures: Vec<Option<String>>,
    pub projection_error: Option<String>,
    /// Whether the catalog's projection left the result as it was.
    pub fast_path: bool,
    pub resolve_error: Option<String>,
    /// What requests are captured with instead of the defaults.
    pub system_prompt: Option<&'static str>,
    pub reasoning: Option<&'static str>,
    /// This many model resolutions change the configuration while they run.
    pub stale_resolves: u32,
    /// The next request emits "old", ignores cancellation and keeps its sink in
    /// [`Fakes::hung`].
    pub hang_next: bool,
    pub prompt_previews: Vec<PreviewInput>,
    pub compaction_captures: usize,
    pub retry_captures: usize,
    pub resolutions: usize,
    /// Held dispatches ignore cancellation.
    pub stubborn: bool,
    /// Admission and result projection wait for [`Fakes::finish_executions`].
    pub hold_admission: bool,
    pub hold_projection: bool,
    /// How many admissions and projections have started.
    pub admissions: usize,
    pub projections: usize,
    /// The progress sinks of the prepared calls.
    pub sinks: Vec<ProgressSink>,
    /// Text streamed by the next requests before their answer arrives.
    pub stream_first: VecDeque<String>,
    /// Cache warming: overrides of the mode, the capture's model, the plan and the limits.
    pub warm_mode: Option<&'static str>,
    pub warm_model: Option<String>,
    pub warm_plan: Option<Value>,
    pub warm_limits: Option<crate::ports::WarmingLimits>,
    pub warm_error: bool,
    /// Refreshes wait for [`Fakes::finish_executions`].
    pub hold_warm: bool,
    pub warms: Vec<(ModelRequest, CancellationToken)>,
    pub copied_configurations: Vec<(String, String)>,
    /// Every conversation the configuration was initialized for.
    pub creations: Vec<String>,
    /// Initialization and project cleanup wait for [`Fakes::finish_executions`].
    pub hold_initialization: bool,
    pub hold_cleanup: bool,
    pub initialization_error: Option<String>,
    /// Title answers wait in [`Fakes::held_titles`].
    pub hold_titles: bool,
    pub title_model: Option<String>,
    pub remote_reads: usize,
    /// Saving prompt context fails with this.
    pub context_error: Option<String>,
    /// The conversation whose model requests never get an answer.
    pub mute: Option<String>,
    /// The sub-agents configuration initialized, with what was applied.
    pub initialized: Vec<(String, Option<String>, Option<Value>)>,
    /// The process references reattachment was tried for.
    pub reattached: Vec<String>,
    pub check_in_times: Option<CheckInTimes>,
}

impl Default for Knobs {
    fn default() -> Self {
        Knobs {
            limits: crate::Limits {
                model_runs: 10,
                parallel_tools: 4,
            },
            policy: BTreeMap::new(),
            suggested_rules: Vec::new(),
            deny_reason: None,
            target: '0',
            blocked: false,
            added_rules: Vec::new(),
            hold: false,
            replay_safe: true,
            host_blocked: false,
            tool_error: None,
            prepared: Vec::new(),
            invalid_arguments: None,
            compaction_settings: json!({}),
            clearing: "off",
            context_window: 100_000,
            retry: RetryPreferences {
                enabled: false,
                max_retries: 0,
                base_delay_ms: 0,
            },
            generation: 0,
            captures: 0,
            released: Vec::new(),
            tools: vec!["echo"],
            profiles: Vec::new(),
            plan: Ok("# Plan".into()),
            plan_profile: "coding".into(),
            preview: Value::Null,
            applied: Vec::new(),
            apply_result: Err(PortError::new("no profiles")),
            cleaned_sessions: Vec::new(),
            deleted_conversations: Vec::new(),
            deleted_projects: Vec::new(),
            unreadable: Vec::new(),
            remotes: Vec::new(),
            title_requests: Vec::new(),
            creation_error: None,
            plan_captures: Vec::new(),
            projection_error: None,
            fast_path: true,
            resolve_error: None,
            system_prompt: None,
            reasoning: None,
            stale_resolves: 0,
            hang_next: false,
            prompt_previews: Vec::new(),
            compaction_captures: 0,
            retry_captures: 0,
            resolutions: 0,
            stubborn: false,
            hold_admission: false,
            hold_projection: false,
            admissions: 0,
            projections: 0,
            sinks: Vec::new(),
            stream_first: VecDeque::new(),
            warm_mode: None,
            warm_model: None,
            warm_plan: None,
            warm_limits: None,
            warm_error: false,
            hold_warm: false,
            warms: Vec::new(),
            copied_configurations: Vec::new(),
            creations: Vec::new(),
            hold_initialization: false,
            hold_cleanup: false,
            initialization_error: None,
            hold_titles: false,
            title_model: None,
            remote_reads: 0,
            context_error: None,
            mute: None,
            initialized: Vec::new(),
            reattached: Vec::new(),
            check_in_times: None,
        }
    }
}

/// Lets held executions end.
#[derive(Default)]
pub struct Finish(tokio::sync::watch::Sender<u64>);

fn blocked_request() -> ConfigurationBlockedRequest {
    serde_json::from_value(json!({
        "diagnostics": [{
            "scope": "user",
            "document": "permissions.json",
            "path": "/config/permissions.json",
            "code": "invalid",
            "pointer": "",
            "affectedCapability": "execution",
            "recoveryChoices": ["reload"],
        }],
    }))
    .unwrap()
}

type Observer = Box<dyn Fn(&Change) + Send>;

#[derive(Default)]
pub struct Fakes {
    pub knobs: Arc<Mutex<Knobs>>,
    /// Ends held executions.
    pub finish: Arc<Finish>,
    running: Mutex<Option<Box<dyn Fn() + Send>>>,
    /// Sees every change as it is published; it must not call back into the engine.
    observer: Mutex<Option<Observer>>,
    pub hung: Mutex<Option<(StreamSink, CancellationToken)>>,
    pub responses: Mutex<VecDeque<Value>>,
    pub requests: Mutex<Vec<ModelRequest>>,
    pub changes: Mutex<Vec<Change>>,
    /// Ends the running background command with an exit code.
    pub exit: tokio::sync::watch::Sender<Option<i64>>,
    /// Tools whose calls need an approval.
    pub approval: Mutex<Vec<String>>,
    /// Cache warming is off until set.
    pub warm: std::sync::atomic::AtomicBool,
    pub held_titles: Mutex<Vec<tokio::sync::oneshot::Sender<String>>>,
    /// The answer of the title model; titles are off without one.
    pub title: Mutex<Option<String>>,
    /// Wakes model requests that wait for a response.
    pub arrived: tokio::sync::Notify,
    /// How many tool calls were dispatched.
    pub dispatched: Arc<std::sync::atomic::AtomicUsize>,
}

impl Fakes {
    fn current(&self, generation: u64) -> IsCurrent {
        let knobs = self.knobs.clone();
        Arc::new(move || knobs.lock().unwrap().generation == generation)
    }

    fn warming_mode(&self) -> nerve_contracts::CacheWarmingMode {
        let on = self.warm.load(std::sync::atomic::Ordering::SeqCst);
        serde_json::from_value(json!(if on { "idle" } else { "off" })).unwrap()
    }
}

impl Fakes {
    pub fn knobs(&self) -> std::sync::MutexGuard<'_, Knobs> {
        self.knobs.lock().unwrap()
    }

    /// Runs when a running row is published.
    pub fn on_running(&self, hook: impl Fn() + Send + 'static) {
        *self.running.lock().unwrap() = Some(Box::new(hook));
    }

    pub fn observe(&self, hook: impl Fn(&Change) + Send + 'static) {
        *self.observer.lock().unwrap() = Some(Box::new(hook));
    }

    pub fn finish_executions(&self) {
        self.finish.0.send_modify(|count| *count += 1);
    }

    pub fn dispatches(&self) -> usize {
        self.dispatched.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub fn respond(&self, message: Value) {
        self.responses.lock().unwrap().push_back(message);
        self.arrived.notify_waiters();
    }

    pub fn bind(self: &Arc<Self>, engine: &Engine) {
        engine.bind(Ports {
            configuration: self.clone(),
            permissions: self.clone(),
            delegation: self.clone(),
            models: self.clone(),
            catalog: self.clone(),
            host: self.clone(),
            processes: self.clone(),
            git_remotes: self.clone(),
            project_cleanup: self.clone(),
            effects: self.clone(),
            titles: self.clone(),
            check_ins: self.clone(),
            changes: self.clone(),
        });
    }
}

impl ChangeSink for Fakes {
    fn send(&self, change: Change) {
        if let Change::ToolCallChanged {
            tool_call: crate::ToolCallChange::Updated(call),
            ..
        } = &change
            && call.state == nerve_contracts::ToolCallState::Running
            && let Some(hook) = self.running.lock().unwrap().as_ref()
        {
            hook();
        }
        if let Some(hook) = self.observer.lock().unwrap().as_ref() {
            hook(&change);
        }
        self.changes.lock().unwrap().push(change);
    }
}

fn spec(name: &str) -> ToolSpec {
    ToolSpec {
        name: name.into(),
        label: name.into(),
        description: name.into(),
        parameters: json!({ "type": "object" }),
    }
}

#[async_trait]
impl Configuration for Fakes {
    async fn capture_request(
        &self,
        input: RequestInput,
        _cancel: CancellationToken,
    ) -> PortResult<RequestCapture> {
        let mut tools = input.core_tools;
        let (generation, id) = {
            let mut knobs = self.knobs();
            tools.extend(knobs.tools.iter().map(|name| spec(name)));
            knobs.captures += 1;
            (knobs.generation, format!("capture{}", knobs.captures))
        };
        let (prompt, reasoning_level) = {
            let knobs = self.knobs();
            (
                knobs.system_prompt.unwrap_or("system"),
                thinking(knobs.reasoning),
            )
        };
        Ok(RequestCapture {
            id,
            model: model(),
            reasoning_level,
            agent_profile: "coding".into(),
            system_prompt: prompt.into(),
            tools,
            is_current: self.current(generation),
        })
    }
    fn release(&self, capture_id: &str) {
        self.knobs().released.push(capture_id.into());
    }
    async fn capture_preview(&self, input: PreviewInput) -> PortResult<Value> {
        self.knobs().prompt_previews.push(input);
        Ok(json!({ "status": "available" }))
    }
    async fn capture_compaction(&self, _id: &str) -> PortResult<CompactionCapture> {
        let (settings, clearing, generation) = {
            let knobs = self.knobs();
            (
                knobs.compaction_settings.clone(),
                knobs.clearing,
                knobs.generation,
            )
        };
        let mut chosen = model();
        let mut warming = self.warming_mode();
        {
            let knobs = self.knobs();
            if let Some(model_id) = knobs.warm_model.clone() {
                chosen.model_id = model_id;
            }
            if let Some(mode) = knobs.warm_mode {
                warming = serde_json::from_value(json!(mode)).unwrap();
            }
        }
        let reasoning_level = {
            let mut knobs = self.knobs();
            knobs.compaction_captures += 1;
            thinking(knobs.reasoning)
        };
        Ok(CompactionCapture {
            model: chosen,
            reasoning_level,
            settings,
            cache_warming: warming,
            tool_output_clearing: serde_json::from_value(json!(clearing)).unwrap(),
            is_current: self.current(generation),
        })
    }
    async fn capture_retry(&self, _id: &str) -> PortResult<RetryPreferences> {
        let mut knobs = self.knobs();
        knobs.retry_captures += 1;
        Ok(knobs.retry)
    }
    async fn resolve_config(&self, context: ContextRow) -> PortResult<ConversationConfig> {
        Ok(config(&context.conversation_id, &context.working_directory))
    }
    async fn prepare_creation(&self, _input: &CreateConversation) -> PortResult<CreationDefaults> {
        if let Some(error) = self.knobs().creation_error.clone() {
            return Err(PortError::new(error));
        }
        Ok(CreationDefaults {
            working_directory: "/work".into(),
        })
    }
    async fn initialize_conversation(
        &self,
        id: &str,
        input: &CreateConversation,
    ) -> PortResult<()> {
        let (hold, error) = {
            let mut knobs = self.knobs();
            knobs.creations.push(id.into());
            (
                knobs.hold_initialization,
                knobs.initialization_error.clone(),
            )
        };
        if hold {
            let mut finish = self.finish.0.subscribe();
            let _ = finish.changed().await;
        }
        if let Some(error) = error {
            return Err(PortError::new(error));
        }
        if input.parent_conversation_id.is_some() {
            self.knobs().initialized.push((
                id.into(),
                input.parent_conversation_id.clone(),
                input.application.clone(),
            ));
        }
        Ok(())
    }
    async fn copy_conversation_configuration(&self, from: &str, to: &str) -> PortResult<()> {
        self.knobs()
            .copied_configurations
            .push((from.into(), to.into()));
        Ok(())
    }
    async fn configure_context(&self, _id: &str, _patch: &ContextPatch) -> PortResult<()> {
        match self.knobs().context_error.clone() {
            Some(error) => Err(PortError::new(error)),
            None => Ok(()),
        }
    }
    async fn profile_preview(&self, _id: &str, _profile: &str) -> PortResult<Value> {
        Ok(self.knobs().preview.clone())
    }
    async fn profile_apply(
        &self,
        input: ProfileApply,
    ) -> PortResult<ConversationSetAgentProfileResult> {
        let mut knobs = self.knobs();
        knobs.applied.push(input);
        let result = knobs.apply_result.clone()?;
        Ok(serde_json::from_value(result).unwrap())
    }
    async fn plan_approval_profile(&self, _id: &str, capture: Option<&str>) -> PortResult<String> {
        let mut knobs = self.knobs();
        knobs.plan_captures.push(capture.map(str::to_owned));
        Ok(knobs.plan_profile.clone())
    }
    async fn read_plan(
        &self,
        _id: &str,
        _path: &str,
        _cancel: CancellationToken,
    ) -> PortResult<String> {
        self.knobs().plan.clone()
    }
}

#[async_trait]
impl Delegation for Fakes {
    async fn usable_profiles(&self, _parent: &str) -> PortResult<Vec<String>> {
        Ok(self.knobs().profiles.clone())
    }
    async fn resolve_profile(&self, _parent: &str, _profile: &str) -> PortResult<ResolvedProfile> {
        let (error, usable) = {
            let knobs = self.knobs();
            (knobs.resolve_error.clone(), knobs.profiles.clone())
        };
        if let Some(error) = error {
            return Err(PortError::new(error));
        }
        if !usable.is_empty() && !usable.iter().any(|name| name == _profile) {
            return Err(PortError::new(format!(
                "Unknown profile \"{_profile}\". Usable: {}",
                usable.join(", ")
            )));
        }
        Ok(ResolvedProfile {
            name: _profile.into(),
            application: json!({ "config": { "agentProfile": _profile } }),
        })
    }
}

/// Reads the knobs at every check, as a policy store in memory would.
struct Policy {
    knobs: Arc<Mutex<Knobs>>,
    call: String,
    tool: String,
    approval: bool,
}

impl Admission for Policy {
    fn check(&self) -> AdmissionDecision {
        let knobs = self.knobs.lock().unwrap();
        if knobs.blocked {
            return AdmissionDecision::Blocked(blocked_request());
        }
        let decision = knobs
            .policy
            .get(&self.tool)
            .or_else(|| knobs.policy.get("*"))
            .copied()
            .unwrap_or(if self.approval { "approval" } else { "allow" });
        let supervision = serde_json::from_value(json!({
            "decision": decision,
            "reason": knobs.deny_reason,
            "suggestedRules": knobs.suggested_rules,
            "authority": {},
        }))
        .unwrap();
        let digest = "0".repeat(64);
        let evidence = serde_json::from_value(json!({
            "binding": {
                "toolCallId": self.call,
                "toolName": self.tool,
                "argumentsDigest": digest,
                "executionTargetDigest": knobs.target.to_string().repeat(64),
                "policyAuthorityDigest": digest,
            },
            "requestGenerations": {},
            "policyGenerations": {},
        }))
        .unwrap();
        AdmissionDecision::Policy {
            supervision: Box::new(supervision),
            evidence: Box::new(evidence),
        }
    }
}

#[async_trait]
impl Permissions for Fakes {
    async fn prepare_admission(&self, input: AdmissionInput) -> PortResult<Box<dyn Admission>> {
        let approval = self.approval.lock().unwrap().contains(&input.tool_name);
        let hold = {
            let mut knobs = self.knobs();
            knobs.admissions += 1;
            knobs.hold_admission
        };
        if hold {
            let mut finish = self.finish.0.subscribe();
            let _ = finish.changed().await;
        }
        Ok(Box::new(Policy {
            knobs: self.knobs.clone(),
            call: input.tool_call_id,
            tool: input.tool_name,
            approval,
        }))
    }
    async fn add_rule(&self, rule: AddRule) -> PortResult<()> {
        self.knobs().added_rules.push(rule);
        Ok(())
    }
}

#[async_trait]
impl Models for Fakes {
    async fn resolve(&self, _selection: &ModelSelection) -> PortResult<ResolvedModel> {
        {
            let mut knobs = self.knobs();
            knobs.resolutions += 1;
            if knobs.stale_resolves > 0 {
                knobs.stale_resolves -= 1;
                knobs.generation += 1;
            }
        }
        Ok(ResolvedModel {
            model: json!({
                "contextWindow": self.knobs().context_window,
                "maxTokens": 8_000,
                "reasoning": true,
            }),
            ..ResolvedModel::default()
        })
    }
    async fn stream(
        &self,
        request: ModelRequest,
        mut sink: StreamSink,
        cancel: CancellationToken,
    ) -> PortResult<Completion> {
        let muted = self.knobs().mute.is_some() && request.session_id == self.knobs().mute;
        self.requests.lock().unwrap().push(request);
        if muted {
            std::future::pending::<()>().await;
        }
        if std::mem::take(&mut self.knobs().hang_next) {
            sink(StreamEvent::TextDelta {
                content_index: 0,
                delta: "old".into(),
            });
            *self.hung.lock().unwrap() = Some((sink, cancel));
            std::future::pending::<()>().await;
            unreachable!();
        }
        let early = self.knobs().stream_first.pop_front();
        if let Some(delta) = early {
            sink(StreamEvent::TextDelta {
                content_index: 0,
                delta,
            });
        }
        // A request without a scripted answer stays open until one arrives.
        let message = loop {
            let arrived = self.arrived.notified();
            tokio::pin!(arrived);
            arrived.as_mut().enable();
            let next = self.responses.lock().unwrap().pop_front();
            if let Some(message) = next {
                break message;
            }
            arrived.await;
        };
        if let Some(error) = message["throw"].as_str() {
            return Err(PortError::new(error));
        }
        let overflow = message["overflow"] == true;
        sink(StreamEvent::TextDelta {
            content_index: 0,
            delta: "…".into(),
        });
        Ok(Completion {
            message,
            context_overflow: overflow,
        })
    }
    async fn retryable(&self, message: &str) -> bool {
        message.contains("transient")
    }
    async fn cleanup_sessions(&self, ids: &[String]) {
        self.knobs().cleaned_sessions.extend_from_slice(ids);
    }
    async fn warming_plan(&self, _request: &ModelRequest) -> PortResult<Value> {
        let plan = self.knobs().warm_plan.clone();
        Ok(plan.unwrap_or_else(|| json!({ "replayable": true, "ttlMs": 60_000, "delayMs": 5 })))
    }
    async fn warming_evaluate(
        &self,
        _model: &Value,
        _prompt_tokens: u64,
        _phase: &str,
    ) -> PortResult<Value> {
        Ok(json!({ "action": "warm" }))
    }
    fn warming_limits(&self) -> crate::ports::WarmingLimits {
        self.knobs().warm_limits.unwrap_or_default()
    }
    async fn warm(
        &self,
        request: ModelRequest,
        cancel: CancellationToken,
    ) -> PortResult<Completion> {
        let (hold, error) = {
            let mut knobs = self.knobs();
            knobs.warms.push((request, cancel.clone()));
            (knobs.hold_warm, knobs.warm_error)
        };
        if hold {
            let mut finish = self.finish.0.subscribe();
            let _ = finish.changed().await;
        }
        let mut message = text(".");
        if error {
            message["stopReason"] = "error".into();
        }
        Ok(Completion {
            message,
            context_overflow: false,
        })
    }
}

#[async_trait]
impl ToolCatalog for Fakes {
    fn definition(&self, tool_name: &str) -> Option<ToolSpec> {
        Some(spec(tool_name))
    }
    async fn argument_errors(
        &self,
        _tool: &str,
        _args: &serde_json::Map<String, Value>,
        _project: Option<&str>,
    ) -> Option<String> {
        self.knobs().invalid_arguments.clone()
    }
    async fn process_output(&self, input: ProcessOutputInput) -> PortResult<String> {
        let output = input
            .output_file
            .and_then(|file| std::fs::read_to_string(file).ok())
            .unwrap_or_default();
        Ok(format!("{}: {output}", input.status))
    }
    async fn project_result(&self, input: ProjectionInput) -> PortResult<Projected> {
        let (error, fast_path, hold) = {
            let mut knobs = self.knobs();
            knobs.projections += 1;
            (
                knobs.projection_error.clone(),
                knobs.fast_path,
                knobs.hold_projection,
            )
        };
        if hold {
            let mut finish = self.finish.0.subscribe();
            let _ = finish.changed().await;
        }
        if let Some(error) = error {
            return Err(PortError::new(error));
        }
        let content = input.result["content"].as_str().unwrap_or_default();
        let preview = match input.complete_result.get("details") {
            Some(details) => json!({ "content": content, "details": details }),
            None => content.into(),
        };
        Ok(Projected {
            blocks: vec![json!({ "type": "text", "text": content })],
            snapshot: json!({
                "version": 1,
                "profile": "source_text",
                "strategy": "unchanged",
                "terminalOutcomePrecedence": false,
                "fastPath": fast_path,
                "recovery": "none",
                "artifactRoles": [],
                "counts": [],
                "originalTextBytes": content.len(),
                "displayedTextBytes": content.len(),
                "originalTextLines": 1,
                "displayedTextLines": 1,
            }),
            user: json!({ "argsPreview": {}, "resultPreview": preview }),
        })
    }
}

struct Background(Arc<Process>, Dispatched);

#[async_trait]
impl Dispatch for Background {
    async fn run(self: Box<Self>, _approved_by_user: bool) -> PortResult<ToolOutcome> {
        self.1.run().await?;
        Ok(ToolOutcome::Backgrounded {
            process: self.0,
            result: json!({ "content": "started", "details": { "backgroundStart": true } }),
        })
    }
}

struct Echo(Value, Dispatched);

/// What every dispatch does: count, wait while held, fail when told to.
struct Dispatched {
    count: Arc<std::sync::atomic::AtomicUsize>,
    knobs: Arc<Mutex<Knobs>>,
    finish: tokio::sync::watch::Receiver<u64>,
    cancel: CancellationToken,
}

impl Dispatched {
    async fn run(&self) -> PortResult<()> {
        self.count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let (hold, stubborn) = {
            let knobs = self.knobs.lock().unwrap();
            (knobs.hold, knobs.stubborn)
        };
        if hold && stubborn {
            let _ = self.finish.clone().changed().await;
        } else if hold {
            let mut finish = self.finish.clone();
            tokio::select! {
                _ = finish.changed() => {}
                () = self.cancel.cancelled() => {
                    return Err(PortError {
                        message: "cancelled".into(),
                        details: None,
                        cancelled: true,
                    });
                }
            }
        }
        match self.knobs.lock().unwrap().tool_error.clone() {
            Some(error) => Err(error),
            None => Ok(()),
        }
    }
}

#[async_trait]
impl Dispatch for Echo {
    async fn run(self: Box<Self>, _approved_by_user: bool) -> PortResult<ToolOutcome> {
        self.1.run().await?;
        if self.0["command"] == "failure" {
            return Err(PortError::new("late failure"));
        }
        Ok(ToolOutcome::Completed {
            result: json!({ "content": self.0["text"] }),
        })
    }
}

#[async_trait]
impl ToolHost for Fakes {
    async fn prepare(&self, call: HostCall) -> PortResult<Prepared> {
        {
            let mut knobs = self.knobs();
            knobs
                .prepared
                .push((call.tool_name.clone(), call.conversation_dir.clone()));
            knobs.sinks.push(call.progress.clone());
            if knobs.host_blocked {
                return Ok(Prepared::Blocked(blocked_request()));
            }
        }
        let dispatched = Dispatched {
            count: self.dispatched.clone(),
            knobs: self.knobs.clone(),
            finish: self.finish.0.subscribe(),
            cancel: call.cancel.clone(),
        };
        let dispatch: Box<dyn Dispatch> = if call.args["background"] == true {
            let folder = call.artifact_dir.parent().unwrap().join("output");
            std::fs::create_dir_all(&folder).unwrap();
            let output = folder.join("output.txt");
            std::fs::write(&output, "building").unwrap();
            let process = Arc::new(Process {
                output,
                exit: self.exit.clone(),
            });
            Box::new(Background(process, dispatched))
        } else {
            Box::new(Echo(call.args.clone(), dispatched))
        };
        Ok(Prepared::Ready {
            args: call.args,
            cwd: call.cwd,
            target: json!({}),
            dispatch,
        })
    }
    fn is_replay_safe(&self, _tool_name: &str) -> bool {
        self.knobs().replay_safe
    }
}

#[async_trait]
impl Processes for Fakes {
    async fn reattach(&self, process: &str) -> PortResult<Option<Arc<dyn BackgroundProcess>>> {
        self.knobs().reattached.push(process.into());
        Ok(None)
    }
}

#[async_trait]
impl GitRemotes for Fakes {
    async fn remotes(&self, _project_id: &str) -> Vec<String> {
        let mut knobs = self.knobs();
        knobs.remote_reads += 1;
        knobs.remotes.clone()
    }
}

#[async_trait]
impl ProjectCleanup for Fakes {
    async fn project_deleted(&self, project_id: &str) {
        let hold = {
            let mut knobs = self.knobs();
            knobs.deleted_projects.push(project_id.into());
            knobs.hold_cleanup
        };
        if hold {
            let mut finish = self.finish.0.subscribe();
            let _ = finish.changed().await;
        }
    }
}

#[async_trait]
impl CoreEffects for Fakes {
    async fn conversations_deleted(&self, ids: &[String]) {
        self.knobs().deleted_conversations.extend_from_slice(ids);
    }
    fn conversation_unreadable(&self, id: &str, operation: &str, message: &str) {
        let entry = format!("{id}: {operation}: {message}");
        self.knobs().unreadable.push(entry);
    }
}

#[async_trait]
impl TitleSettingsSource for Fakes {
    fn title_settings(&self) -> TitleSettings {
        let mut chosen = model();
        if let Some(model_id) = self.knobs().title_model.clone() {
            chosen.model_id = model_id;
        }
        TitleSettings {
            enabled: self.title.lock().unwrap().is_some(),
            model: Some(chosen),
        }
    }
    async fn generate_title(&self, request: TitleRequest) -> PortResult<String> {
        let hold = {
            let mut knobs = self.knobs();
            knobs.title_requests.push(request);
            knobs.hold_titles
        };
        if hold {
            let (sender, answer) = tokio::sync::oneshot::channel();
            self.held_titles.lock().unwrap().push(sender);
            return answer.await.map_err(|_| PortError::new("dropped"));
        }
        Ok(self.title.lock().unwrap().clone().unwrap_or_default())
    }
}

impl CheckInSettingsSource for Fakes {
    fn check_in_times(&self) -> Option<CheckInTimes> {
        self.knobs().check_in_times
    }
}

pub struct Harness {
    pub engine: Engine,
    pub fakes: Arc<Fakes>,
    pub project_id: String,
    pub data_dir: PathBuf,
    /// Removed when the harness is dropped.
    _home: tempfile::TempDir,
}

impl Harness {
    pub async fn new() -> Harness {
        let home = tempfile::tempdir().unwrap();
        let data_dir = home.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let fakes = Arc::new(Fakes::default());
        let engine = Harness::engine(&data_dir, &fakes);
        engine.start().await.unwrap();
        let project = engine
            .create_project(NewProject {
                id: None,
                name: "project".into(),
                directory: "/work".into(),
            })
            .await
            .unwrap();
        Harness {
            engine,
            fakes,
            project_id: project.id,
            data_dir,
            _home: home,
        }
    }

    fn engine(data_dir: &std::path::Path, fakes: &Arc<Fakes>) -> Engine {
        let db = Db::open(
            data_dir.join("nerve.sqlite"),
            Arc::new(|error| panic!("{error}")),
        )
        .unwrap();
        let engine = Engine::new(Options {
            db,
            clock: Arc::new(crate::SystemClock),
            ids: Arc::new(crate::RandomIds),
            data_dir: data_dir.into(),
            inline_files: true,
            limits: fakes.knobs().limits,
        });
        fakes.bind(&engine);
        engine
    }

    /// The server stops and starts again over the same home.
    pub async fn restart(&mut self) {
        self.engine.close().await.unwrap();
        self.engine = Harness::engine(&self.data_dir, &self.fakes);
        self.engine.start().await.unwrap();
    }

    /// Runs a read or a write on the database, for what no operation shows.
    pub async fn db<T: Send + 'static>(
        &self,
        work: impl FnOnce(&nerve_storage::db::rusqlite::Connection) -> T + Send + 'static,
    ) -> T {
        self.engine.read_db(move |db| Ok(work(db))).await.unwrap()
    }

    /// Stops the server; [`Harness::reopen`] gives the engine of the next start.
    pub async fn shutdown(&self) {
        self.engine.close().await.unwrap();
    }

    /// Starts again in the background: recovery may wait for a held execution.
    pub async fn restart_in_background(&mut self) -> tokio::task::JoinHandle<()> {
        self.shutdown().await;
        self.engine = Harness::engine(&self.data_dir, &self.fakes);
        let engine = self.engine.clone();
        tokio::spawn(async move { engine.start().await.unwrap() })
    }

    /// Inserts a tool call of the user, as `bash.run` does, and starts it. Returns once it
    /// has settled or paused.
    pub async fn command(&self, conversation_id: &str, tool: &str, command: &str) -> String {
        let id = self.insert_command(conversation_id, tool, command).await;
        self.engine
            .start_calls(std::slice::from_ref(&id))
            .await
            .unwrap();
        id
    }

    pub async fn insert_command(&self, conversation_id: &str, tool: &str, command: &str) -> String {
        let id = self.engine.new_id("tool");
        let row: nerve_contracts::ToolCall = serde_json::from_value(json!({
            "id": id,
            "conversationId": conversation_id,
            "turnId": self.engine.new_id("turn"),
            "providerCallId": null,
            "assistantEventId": null,
            "contentIndex": null,
            "origin": "user",
            "toolName": tool,
            "arguments": { "command": command },
            "state": "supervising",
            "supervision": null,
            "interaction": null,
            "executionClaim": null,
            "updatedAt": self.engine.now(),
        }))
        .unwrap();
        self.engine
            .unit(move |unit| crate::store::tool_calls::insert(unit.db, &row))
            .await
            .unwrap();
        id
    }

    pub async fn call(&self, id: &str) -> Option<nerve_contracts::ToolCall> {
        self.engine.call(id).await.unwrap()
    }

    /// Changes a stored row behind the engine, as the reference tests do.
    pub async fn patch_call(&self, id: &str, patch: Value) {
        let mut row = serde_json::to_value(self.call(id).await.unwrap()).unwrap();
        for (key, value) in patch.as_object().unwrap() {
            row[key] = value.clone();
        }
        let row: nerve_contracts::ToolCall = serde_json::from_value(row).unwrap();
        self.engine
            .unit(move |unit| crate::store::tool_calls::update(unit.db, &row))
            .await
            .unwrap();
    }

    pub async fn resolve(
        &self,
        call_id: &str,
        request_id: &str,
        resolution: Value,
    ) -> crate::Result<()> {
        let params = serde_json::from_value(json!({
            "toolCallId": call_id,
            "resolutionRequestId": request_id,
            "resolution": resolution,
        }))
        .unwrap();
        self.engine.resolve_interaction(params).await.map(drop)
    }

    pub async fn events(&self, conversation_id: &str) -> Vec<crate::Event> {
        let id = conversation_id.to_owned();
        self.db(move |db| crate::store::events::since(db, &id, 0).unwrap())
            .await
    }

    /// The payloads of the events of a type.
    pub async fn payloads(&self, conversation_id: &str, kind: &str) -> Vec<Value> {
        self.events(conversation_id)
            .await
            .into_iter()
            .filter(|event| serde_json::to_value(event.kind).unwrap() == kind)
            .map(|event| event.payload)
            .collect()
    }

    /// A sub-agent's conversation under `parent`.
    pub async fn child(&self, parent: &str) -> String {
        self.engine
            .create_conversation(CreateConversation {
                project_id: self.project_id.clone(),
                parent_conversation_id: Some(parent.into()),
                ..CreateConversation::default()
            })
            .await
            .unwrap()
            .conversation
            .id
    }

    pub async fn conversation(&self) -> String {
        self.engine
            .create_conversation(CreateConversation {
                project_id: self.project_id.clone(),
                ..CreateConversation::default()
            })
            .await
            .unwrap()
            .conversation
            .id
    }

    pub fn respond(&self, message: Value) {
        self.fakes.respond(message);
    }

    pub async fn prompt(&self, conversation_id: &str, input_id: &str, text: &str) {
        self.engine
            .submit_input(
                serde_json::from_value(json!({
                    "conversationId": conversation_id,
                    "inputId": input_id,
                    "text": text,
                    "source": "user",
                }))
                .unwrap(),
            )
            .await
            .unwrap();
    }

    /// The history as `type` or `system_event:transition` names.
    pub async fn history(&self, conversation_id: &str) -> Vec<String> {
        let id = conversation_id.to_owned();
        self.engine
            .read_db(move |db| crate::store::events::since(db, &id, 0))
            .await
            .unwrap()
            .iter()
            .map(|event| match event.execution_state() {
                Some((transition, _)) => transition.to_owned(),
                None => serde_json::to_value(event.kind)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_owned(),
            })
            .collect()
    }

    /// Waits until `check` holds for the snapshot.
    pub async fn until(
        &self,
        conversation_id: &str,
        check: impl Fn(&nerve_contracts::ConversationSnapshot) -> bool,
    ) -> nerve_contracts::ConversationSnapshot {
        for _ in 0..1000 {
            let snapshot = self.engine.snapshot(conversation_id).await.unwrap();
            if check(&snapshot) {
                return snapshot;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!(
            "condition not reached; history: {:?} {:?}",
            self.history(conversation_id).await,
            self.engine
                .snapshot(conversation_id)
                .await
                .unwrap()
                .tool_calls
        );
    }
}

/// Waits for a condition that only awaiting can read.
macro_rules! eventually {
    ($condition:expr) => {{
        let mut tries = 0;
        while !$condition {
            tries += 1;
            assert!(
                tries < 1000,
                "condition not reached: {}",
                stringify!($condition)
            );
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    }};
}
pub(crate) use eventually;
