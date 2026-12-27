//! The reference's `quick-script-broker.test.ts`.

use super::*;
use std::collections::VecDeque;
use std::path::Path;
use std::sync::Mutex;

use nerve_core::ports::{AddRule, Admission, AdmissionInput, PortError, PortResult};
use nerve_extensions::engine::{CallServices, ForeignHost, ScopeServices, TurnScope};
use nerve_extensions::quick::LibrarySources;
use nerve_extensions::runtime::{RuntimeServices, WebServices};
use nerve_extensions::script::MethodRisk;
use nerve_net::{NetworkSettings, UrlGuard};
use nerve_tools::compat_js::{CompatBundle, HtmlHost};
use nerve_tools::exec::FileQueue;

#[derive(Default)]
struct Policy {
    /// `stale`, `allow`, `deny` or `approval`, in order; `allow` when empty.
    verdicts: Mutex<VecDeque<&'static str>>,
    inputs: Mutex<Vec<(String, Value, Value)>>,
}

struct Verdict(&'static str);

impl Admission for Verdict {
    fn check(&self) -> AdmissionDecision {
        if self.0 == "stale" {
            return AdmissionDecision::Stale;
        }
        let supervision = json!({
            "decision": self.0,
            "reason": "read-only mode",
            "suggestedRules": [],
            "authority": {},
        });
        let digest = "0".repeat(64);
        let evidence = json!({
            "binding": {
                "toolCallId": "call",
                "toolName": "quick_script",
                "argumentsDigest": digest,
                "executionTargetDigest": digest,
                "policyAuthorityDigest": digest,
            },
            "requestGenerations": {},
            "policyGenerations": {},
        });
        AdmissionDecision::Policy {
            supervision: Box::new(serde_json::from_value(supervision).unwrap()),
            evidence: Box::new(serde_json::from_value(evidence).unwrap()),
        }
    }
}

#[async_trait]
impl Permissions for Policy {
    async fn prepare_admission(&self, input: AdmissionInput) -> PortResult<Box<dyn Admission>> {
        let mut inputs = self.inputs.lock().unwrap();
        inputs.push((input.tool_name, input.args, input.target));
        let verdict = self.verdicts.lock().unwrap().pop_front();
        Ok(Box::new(Verdict(verdict.unwrap_or("allow"))))
    }

    async fn add_rule(&self, _: AddRule) -> PortResult<()> {
        Err(PortError::new("not used"))
    }
}

struct NoHost;

#[async_trait]
impl ForeignHost for NoHost {
    async fn turn(&self, _: TurnScope<'_>) -> Result<ScopeServices, String> {
        Err("not used".into())
    }
    async fn call(&self, _: &HostCall, _: bool) -> Result<CallServices, String> {
        Err("not used".into())
    }
}

struct NoLibraries;

impl LibrarySources for NoLibraries {
    fn source(&self, file: &str) -> Result<String, String> {
        Err(format!("no library {file}"))
    }
}

struct Fixture {
    policy: Arc<Policy>,
    engine: Arc<Engine>,
    libraries: PolicyHost,
}

impl Fixture {
    fn new() -> Self {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../nerve-tools/assets");
        let bundle = CompatBundle::load(&assets).unwrap();
        let libraries = PolicyHost::start(bundle.clone()).unwrap();
        let engine = Arc::new(Engine {
            catalog: Arc::new(Catalog::new(None).unwrap()),
            runtime: RuntimeServices {
                files: FileQueue::default(),
                libraries: libraries.clone(),
                web: WebServices {
                    guard: UrlGuard::default(),
                    network: NetworkSettings::default(),
                    html: HtmlHost::new(bundle),
                    allow_private_network: false,
                },
            },
            libraries: Arc::new(NoLibraries),
            host: Arc::new(NoHost),
        });
        Self {
            policy: Arc::default(),
            engine,
            libraries,
        }
    }

    /// A broker of a script a person approved (`by_user`) at the risk `ceiling`.
    fn broker(&self, by_user: bool, ceiling: ScriptRisk, verdicts: &[&'static str]) -> Broker {
        *self.policy.verdicts.lock().unwrap() = verdicts.iter().copied().collect();
        Broker {
            engine: self.engine.clone(),
            permissions: self.policy.clone(),
            tools: Arc::new(ToolCatalog::new().unwrap()),
            policy: self.libraries.clone(),
            tool_call_id: "call".into(),
            conversation_id: "c".into(),
            project_dir: "/p".into(),
            cwd: "/p".into(),
            origin: ToolCallOrigin::Model,
            capture_id: None,
            cancel: Default::default(),
            approved_by_user: by_user,
            ceiling,
        }
    }

    fn checked(&self) -> Vec<String> {
        let inputs = self.policy.inputs.lock().unwrap();
        inputs.iter().map(|input| input.0.clone()).collect()
    }
}

fn operation(name: &str, risk: MethodRisk, targets: &[&str]) -> NestedRequest {
    NestedRequest::Operation {
        operation: name.into(),
        targets: targets.iter().map(|t| (*t).to_owned()).collect(),
        risk,
    }
}

fn tool(name: &str, args: Value) -> NestedRequest {
    NestedRequest::Tool {
        tool_name: name.into(),
        args,
    }
}

fn message(result: Result<(), SdkError>) -> String {
    result.expect_err("refused").message
}

#[tokio::test]
async fn an_operation_is_checked_as_a_quick_script_request_and_stale_is_retried() {
    let fixture = Fixture::new();
    let broker = fixture.broker(true, ScriptRisk::Read, &["stale", "allow"]);
    let request = operation(
        "jira.issues.get",
        MethodRisk::ExternalRead,
        &["jira:issue/APP-1"],
    );
    broker.authorize(request).await.unwrap();
    let inputs = fixture.policy.inputs.lock().unwrap();
    assert_eq!(inputs.len(), 2);
    assert_eq!(inputs[1].0, "quick_script");
    assert_eq!(
        inputs[1].1,
        json!({
            "operation": "jira.issues.get",
            "targets": ["jira:issue/APP-1"],
            "risk": "external_read",
        })
    );
    assert_eq!(inputs[1].2["kind"], "quick_script_nested");
}

#[tokio::test]
async fn an_unknown_namespace_is_refused_before_policy() {
    let fixture = Fixture::new();
    let broker = fixture.broker(true, ScriptRisk::Read, &[]);
    for name in [
        "jira.issues.create",
        "confluence.pages.update",
        "jira.request",
    ] {
        let request = operation(name, MethodRisk::ExternalRead, &[]);
        broker.authorize(request).await.unwrap();
    }
    let request = operation("bash.run", MethodRisk::ExternalRead, &[]);
    assert_eq!(
        message(broker.authorize(request).await),
        "bash.run: not available to quick_script"
    );
    assert_eq!(fixture.checked().len(), 3);
}

#[tokio::test]
async fn deny_wins_over_the_approved_risk_and_names_the_call() {
    let fixture = Fixture::new();
    let broker = fixture.broker(true, ScriptRisk::Destructive, &["deny"]);
    let request = operation(
        "jira.issues.get",
        MethodRisk::ExternalRead,
        &["jira:issue/APP-1"],
    );
    assert_eq!(
        message(broker.authorize(request).await),
        "jira.issues.get \u{b7} jira:issue/APP-1: denied (read-only mode)"
    );
}

#[tokio::test]
async fn an_approval_runs_only_within_the_approved_risk() {
    let fixture = Fixture::new();
    let read = operation("jira.issues.get", MethodRisk::ExternalRead, &[]);
    let broker = fixture.broker(true, ScriptRisk::ExternalRead, &["approval", "approval"]);
    broker.authorize(read).await.unwrap();
    let create = operation(
        "jira.issues.create",
        MethodRisk::ExternalWrite,
        &["jira:project/APP"],
    );
    assert_eq!(
        message(broker.authorize(create).await),
        "jira.issues.create \u{b7} jira:project/APP: script was approved for external read \
         operations; this call needs external write approval (read-only mode)"
    );

    // A workspace write ceiling admits external writes (equal rank), not destructive calls.
    let broker = fixture.broker(true, ScriptRisk::WorkspaceWrite, &["approval", "approval"]);
    let add = operation("confluence.comments.add", MethodRisk::ExternalWrite, &[]);
    broker.authorize(add).await.unwrap();
    let delete = operation("confluence.comments.delete", MethodRisk::Destructive, &[]);
    assert_eq!(
        message(broker.authorize(delete).await),
        "confluence.comments.delete: script was approved for workspace write operations; this \
         call needs destructive approval (read-only mode)"
    );
}

#[tokio::test]
async fn a_rule_allowed_script_has_no_ceiling() {
    let fixture = Fixture::new();
    let get = || operation("jira.issues.get", MethodRisk::ExternalRead, &[]);
    let broker = fixture.broker(
        false,
        ScriptRisk::Destructive,
        &["allow", "approval", "deny"],
    );
    broker.authorize(get()).await.unwrap();
    assert_eq!(
        message(broker.authorize(get()).await),
        "jira.issues.get: needs external read approval, but the script was allowed by a rule \
         rather than approved (read-only mode)"
    );
    assert!(broker.authorize(get()).await.is_err());
}

#[tokio::test]
async fn only_the_remaining_direct_tools_are_brokered() {
    let fixture = Fixture::new();
    let broker = fixture.broker(true, ScriptRisk::Destructive, &[]);
    for name in ["python_exec", "quick_script"] {
        assert!(broker.authorize(tool(name, json!({}))).await.is_err());
    }
    assert!(fixture.checked().is_empty());
    let calls = [
        ("bash", json!({ "command": "pnpm dev" })),
        ("read", json!({ "path": "chart.png" })),
        ("write", json!({ "path": "a.txt", "content": "" })),
        ("edit", json!({ "path": "a.txt", "edits": [] })),
        ("find", json!({ "pattern": "*.ts" })),
        ("grep", json!({ "pattern": "TODO" })),
        ("web_fetch", json!({ "url": "https://example.com" })),
    ];
    for (name, args) in calls.clone() {
        broker.authorize(tool(name, args)).await.unwrap();
    }
    assert_eq!(fixture.checked(), calls.map(|call| call.0));
}
