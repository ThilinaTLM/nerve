//! Fakes of the engine's ports and a harness over a fresh database.

use crate::ports::*;
use crate::{Change, ChangeSink, Engine, NewProject, Options, Ports};
use async_trait::async_trait;
use nerve_contracts::{
    ConversationConfig, ConversationSetAgentProfileResult, ModelSelection, ThinkingLevel,
};
use nerve_storage::db::Db;
use serde_json::{Value, json};
use std::collections::VecDeque;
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

#[derive(Default)]
pub struct Fakes {
    pub responses: Mutex<VecDeque<Value>>,
    pub requests: Mutex<Vec<ModelRequest>>,
    pub changes: Mutex<Vec<Change>>,
    /// Ends the running background command with an exit code.
    pub exit: tokio::sync::watch::Sender<Option<i64>>,
    /// Tools whose calls need an approval.
    pub approval: Mutex<Vec<String>>,
    /// Cache warming is off until set.
    pub warm: std::sync::atomic::AtomicBool,
    /// The answer of the title model; titles are off without one.
    pub title: Mutex<Option<String>>,
    /// Wakes model requests that wait for a response.
    pub arrived: tokio::sync::Notify,
    /// How many tool calls were dispatched.
    pub dispatched: Arc<std::sync::atomic::AtomicUsize>,
}

impl Fakes {
    fn warming_mode(&self) -> nerve_contracts::CacheWarmingMode {
        let on = self.warm.load(std::sync::atomic::Ordering::SeqCst);
        serde_json::from_value(json!(if on { "idle" } else { "off" })).unwrap()
    }
}

impl Fakes {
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
            changes: self.clone(),
        });
    }
}

impl ChangeSink for Fakes {
    fn send(&self, change: Change) {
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
        tools.push(spec("echo"));
        Ok(RequestCapture {
            id: "capture".into(),
            model: model(),
            reasoning_level: ThinkingLevel::Off,
            agent_profile: "coding".into(),
            system_prompt: "system".into(),
            tools,
            is_current: Arc::new(|| true),
        })
    }
    async fn capture_preview(&self, _input: PreviewInput) -> PortResult<Value> {
        Ok(Value::Null)
    }
    async fn capture_compaction(&self, _id: &str) -> PortResult<CompactionCapture> {
        Ok(CompactionCapture {
            model: model(),
            reasoning_level: ThinkingLevel::Off,
            settings: json!({}),
            cache_warming: self.warming_mode(),
            tool_output_clearing: serde_json::from_value(json!("off")).unwrap(),
            is_current: Arc::new(|| true),
        })
    }
    async fn capture_retry(&self, _id: &str) -> PortResult<RetryPreferences> {
        Ok(RetryPreferences {
            enabled: false,
            max_retries: 0,
            base_delay_ms: 0,
        })
    }
    async fn resolve_config(&self, context: ContextRow) -> PortResult<ConversationConfig> {
        Ok(config(&context.conversation_id, &context.working_directory))
    }
    async fn prepare_creation(&self, _input: &CreateConversation) -> PortResult<CreationDefaults> {
        Ok(CreationDefaults {
            working_directory: "/work".into(),
        })
    }
    async fn initialize_conversation(
        &self,
        _id: &str,
        _input: &CreateConversation,
    ) -> PortResult<()> {
        Ok(())
    }
    async fn copy_conversation_configuration(&self, _from: &str, _to: &str) -> PortResult<()> {
        Ok(())
    }
    async fn configure_context(&self, _id: &str, _patch: &ContextPatch) -> PortResult<()> {
        Ok(())
    }
    async fn profile_preview(&self, _id: &str, _profile: &str) -> PortResult<Value> {
        Ok(Value::Null)
    }
    async fn profile_apply(
        &self,
        _input: ProfileApply,
    ) -> PortResult<ConversationSetAgentProfileResult> {
        Err(PortError::new("no profiles"))
    }
    async fn plan_approval_profile(&self, _id: &str, _capture: Option<&str>) -> PortResult<String> {
        Ok("coding".into())
    }
    async fn read_plan(
        &self,
        _id: &str,
        _path: &str,
        _cancel: CancellationToken,
    ) -> PortResult<String> {
        Ok("# Plan".into())
    }
}

#[async_trait]
impl Delegation for Fakes {
    async fn usable_profiles(&self, _parent: &str) -> PortResult<Vec<String>> {
        Ok(Vec::new())
    }
    async fn resolve_profile(&self, _parent: &str, _profile: &str) -> PortResult<ResolvedProfile> {
        Ok(ResolvedProfile {
            name: _profile.into(),
            application: json!({ "config": { "agentProfile": _profile } }),
        })
    }
}

struct Policy(AdmissionDecision);

impl Admission for Policy {
    fn check(&self) -> AdmissionDecision {
        self.0.clone()
    }
}

#[async_trait]
impl Permissions for Fakes {
    async fn prepare_admission(&self, input: AdmissionInput) -> PortResult<Box<dyn Admission>> {
        let approval = self.approval.lock().unwrap().contains(&input.tool_name);
        let digest = "0".repeat(64);
        let supervision = serde_json::from_value(json!({
            "decision": if approval { "approval" } else { "allow" },
            "suggestedRules": [],
            "authority": {},
        }))
        .unwrap();
        let evidence = serde_json::from_value(json!({
            "binding": {
                "toolCallId": input.tool_call_id,
                "toolName": input.tool_name,
                "argumentsDigest": digest,
                "executionTargetDigest": digest,
                "policyAuthorityDigest": digest,
            },
            "requestGenerations": {},
            "policyGenerations": {},
        }))
        .unwrap();
        Ok(Box::new(Policy(AdmissionDecision::Policy {
            supervision: Box::new(supervision),
            evidence: Box::new(evidence),
        })))
    }
    async fn add_rule(&self, _rule: AddRule) -> PortResult<()> {
        Ok(())
    }
}

#[async_trait]
impl Models for Fakes {
    async fn resolve(&self, _selection: &ModelSelection) -> PortResult<ResolvedModel> {
        Ok(ResolvedModel {
            model: json!({ "contextWindow": 100_000, "maxTokens": 8_000 }),
            ..ResolvedModel::default()
        })
    }
    async fn stream(
        &self,
        request: ModelRequest,
        mut sink: StreamSink,
        _cancel: CancellationToken,
    ) -> PortResult<Completion> {
        self.requests.lock().unwrap().push(request);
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
        sink(StreamEvent::TextDelta {
            content_index: 0,
            delta: "…".into(),
        });
        Ok(Completion {
            message,
            context_overflow: false,
        })
    }
    async fn retryable(&self, _message: &str) -> bool {
        false
    }
    async fn warming_plan(&self, _request: &ModelRequest) -> PortResult<Value> {
        Ok(json!({ "replayable": true, "ttlMs": 60_000, "delayMs": 5 }))
    }
    async fn warming_evaluate(
        &self,
        _model: &Value,
        _prompt_tokens: u64,
        _phase: &str,
    ) -> PortResult<Value> {
        Ok(json!({ "action": "warm" }))
    }
    async fn warm(
        &self,
        _request: ModelRequest,
        _cancel: CancellationToken,
    ) -> PortResult<Completion> {
        Ok(Completion {
            message: text("."),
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
        None
    }
    async fn process_output(&self, input: ProcessOutputInput) -> PortResult<String> {
        let output = input
            .output_file
            .and_then(|file| std::fs::read_to_string(file).ok())
            .unwrap_or_default();
        Ok(format!("{}: {output}", input.status))
    }
    async fn project_result(&self, input: ProjectionInput) -> PortResult<Projected> {
        let content = input.result["content"].as_str().unwrap_or_default();
        Ok(Projected {
            blocks: vec![json!({ "type": "text", "text": content })],
            snapshot: json!({
                "version": 1,
                "profile": "source_text",
                "strategy": "unchanged",
                "terminalOutcomePrecedence": false,
                "fastPath": true,
                "recovery": "none",
                "artifactRoles": [],
                "counts": [],
                "originalTextBytes": content.len(),
                "displayedTextBytes": content.len(),
                "originalTextLines": 1,
                "displayedTextLines": 1,
            }),
            user: json!({ "argsPreview": {}, "resultPreview": content }),
        })
    }
}

struct Background(Arc<Process>);

#[async_trait]
impl Dispatch for Background {
    async fn run(self: Box<Self>, _approved_by_user: bool) -> PortResult<ToolOutcome> {
        Ok(ToolOutcome::Backgrounded {
            process: self.0,
            result: json!({ "content": "started", "details": { "backgroundStart": true } }),
        })
    }
}

struct Echo(Value, Arc<std::sync::atomic::AtomicUsize>);

#[async_trait]
impl Dispatch for Echo {
    async fn run(self: Box<Self>, _approved_by_user: bool) -> PortResult<ToolOutcome> {
        self.1.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(ToolOutcome::Completed {
            result: json!({ "content": self.0["text"] }),
        })
    }
}

#[async_trait]
impl ToolHost for Fakes {
    async fn prepare(&self, call: HostCall) -> PortResult<Prepared> {
        let dispatch: Box<dyn Dispatch> = if call.args["background"] == true {
            let folder = call.artifact_dir.parent().unwrap().join("output");
            std::fs::create_dir_all(&folder).unwrap();
            let output = folder.join("output.txt");
            std::fs::write(&output, "building").unwrap();
            Box::new(Background(Arc::new(Process {
                output,
                exit: self.exit.clone(),
            })))
        } else {
            Box::new(Echo(call.args.clone(), self.dispatched.clone()))
        };
        Ok(Prepared::Ready {
            args: call.args,
            cwd: call.cwd,
            target: json!({}),
            dispatch,
        })
    }
    fn is_replay_safe(&self, _tool_name: &str) -> bool {
        true
    }
}

#[async_trait]
impl Processes for Fakes {
    async fn reattach(&self, _process: &str) -> PortResult<Option<Arc<dyn BackgroundProcess>>> {
        Ok(None)
    }
}

#[async_trait]
impl GitRemotes for Fakes {
    async fn remotes(&self, _project_id: &str) -> Vec<String> {
        Vec::new()
    }
}

#[async_trait]
impl ProjectCleanup for Fakes {
    async fn project_deleted(&self, _project_id: &str) {}
}

#[async_trait]
impl CoreEffects for Fakes {
    async fn conversations_deleted(&self, _ids: &[String]) {}
    fn conversation_unreadable(&self, id: &str, operation: &str, message: &str) {
        panic!("{id}: {operation}: {message}");
    }
}

#[async_trait]
impl TitleSettingsSource for Fakes {
    fn title_settings(&self) -> TitleSettings {
        TitleSettings {
            enabled: self.title.lock().unwrap().is_some(),
            model: Some(model()),
        }
    }
    async fn generate_title(&self, _request: TitleRequest) -> PortResult<String> {
        Ok(self.title.lock().unwrap().clone().unwrap_or_default())
    }
}

pub struct Harness {
    pub engine: Engine,
    pub fakes: Arc<Fakes>,
    pub project_id: String,
    /// Removed when the harness is dropped.
    _home: tempfile::TempDir,
}

impl Harness {
    pub async fn new() -> Harness {
        let home = tempfile::tempdir().unwrap();
        let data_dir = home.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let db = Db::open(
            data_dir.join("nerve.sqlite"),
            Arc::new(|error| panic!("{error}")),
        )
        .unwrap();
        let fakes = Arc::new(Fakes::default());
        let engine = Engine::new(Options {
            db,
            clock: Arc::new(crate::SystemClock),
            ids: Arc::new(crate::RandomIds),
            data_dir,
            inline_files: true,
        });
        fakes.bind(&engine);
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
            _home: home,
        }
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
