//! Runs a script in the sandbox. A script that fails, times out or is cancelled still
//! yields a result (error text, status line, non-zero exit code); only invalid
//! arguments and a sandbox that does not start fail the call.

use super::LibrarySources;
use super::dts::declaration_line;
use super::error::{HostErrorCode, SdkError};
use super::limits::{SCRIPT_MAX_SDK_CALLS, SCRIPT_MEMORY_BYTES, SCRIPT_OUTPUT_BYTES};
use super::method::{NestedCheck, RunEnv, RunHost};
use super::prelude;
use super::registry::{Registry, SdkMethod};
use super::report::{self, CallLog, Known, truncate};
use crate::script::{MethodRisk, result_expressions};
use async_trait::async_trait;
use nerve_contracts::{
    QuickScriptArtifact, QuickScriptHostCallOutcome, QuickScriptLiveCall, QuickScriptResultDetails,
    QuickScriptResultDetailsStatus,
};
use nerve_sandbox::{
    HostCalls, MAX_ACTIVE_SCRIPTS, ScriptError, ScriptLimits, ScriptOutcome, ScriptRequest,
    ScriptStatus, run_script,
};
use regex::Regex;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

pub const MAX_CODE_CHARS: usize = 100_000;
const DEFAULT_TIMEOUT_SECONDS: f64 = 120.0;
const MAX_TIMEOUT_SECONDS: f64 = 600.0;
/// How long calls aborted at the end of a run get to settle before the result is built.
const SETTLE_GRACE: Duration = Duration::from_secs(3);
/// The host method of `sleep` and the timers. Bounded by the timeout, so uncounted.
const SLEEP_METHOD: &str = "__sleep";

/// What a nested call is checked as.
#[derive(Clone, Debug, PartialEq)]
pub enum NestedRequest {
    Operation {
        operation: String,
        targets: Vec<String>,
        risk: MethodRisk,
    },
    Tool {
        tool_name: String,
        args: Value,
    },
}

/// Admits the calls a script makes. A refusal's message reaches the script as `DENIED`.
#[async_trait]
pub trait NestedAuthorizer: Send + Sync {
    async fn authorize(&self, request: NestedRequest) -> Result<(), SdkError>;
}

/// The arguments of a `quick_script` call.
pub struct ScriptArguments {
    pub code: String,
    pub timeout_seconds: Option<f64>,
}

/// A tool call that could not run at all.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ToolFailure(pub String);

impl ScriptArguments {
    pub fn parse(args: &Value) -> Result<Self, ToolFailure> {
        let code = args.get("code").and_then(Value::as_str).unwrap_or_default();
        if nerve_compat::text::trim(code).is_empty() {
            return Err(ToolFailure(
                "Tool argument 'code' must be a non-empty string.".into(),
            ));
        }
        let length = nerve_compat::utf16::len(code);
        if length > MAX_CODE_CHARS {
            return Err(ToolFailure(format!(
                "Tool argument 'code' is too long ({length} chars; max {MAX_CODE_CHARS})."
            )));
        }
        Ok(Self {
            code: code.to_string(),
            timeout_seconds: args.get("timeout").and_then(Value::as_f64),
        })
    }

    fn timeout(&self) -> Duration {
        let seconds = match self.timeout_seconds {
            Some(s) if s.is_finite() && s > 0.0 => s.floor().clamp(1.0, MAX_TIMEOUT_SECONDS),
            _ => DEFAULT_TIMEOUT_SECONDS,
        };
        Duration::from_secs_f64(seconds)
    }
}

pub struct ScriptInput {
    pub arguments: ScriptArguments,
    pub host: RunHost,
    pub authorizer: Arc<dyn NestedAuthorizer>,
    /// Live call rows for the tool card. Must not block.
    pub live: Box<dyn Fn(QuickScriptLiveCall) + Send>,
    pub cancel: CancellationToken,
}

#[derive(Debug)]
pub struct ScriptResult {
    pub content: String,
    pub exit_code: i32,
    pub details: QuickScriptResultDetails,
}

pub struct Executor {
    pub registry: Arc<Registry>,
    pub libraries: Arc<dyn LibrarySources>,
}

/// The state the script's host calls share.
struct Calls {
    env: Arc<RunEnv>,
    authorizer: Arc<dyn NestedAuthorizer>,
    log: Mutex<CallLog>,
    /// The first 401, which ends the script.
    unauthorized: Mutex<Option<String>>,
    /// Methods whose declaration a failed call already carried.
    taught: Mutex<HashSet<String>>,
    /// Which calls finished after the script did, by sequence number.
    late: Mutex<HashSet<usize>>,
    running: watch::Sender<usize>,
}

/// A script-side error carries its code as a `[CODE] ` prefix.
fn host_failure(code: HostErrorCode, message: &str) -> String {
    format!("[{}] {message}", code.as_str())
}

/// A 403 names the resource; other messages pass through.
fn failure_message(error: &SdkError, resource: &str) -> String {
    if error.code == HostErrorCode::Forbidden && !resource.is_empty() {
        format!("no access to {resource}")
    } else {
        error.message.clone()
    }
}

impl Calls {
    async fn sleep(&self, args: &str) -> Result<String, String> {
        let ms = serde_json::from_str::<Value>(args)
            .ok()
            .and_then(|v| v.get(0).and_then(Value::as_f64))
            .filter(|ms| ms.is_finite())
            .unwrap_or(0.0)
            .clamp(0.0, 1e12);
        tokio::select! {
            () = self.env.cancel.cancelled() => Err("the script has finished".into()),
            () = tokio::time::sleep(Duration::from_secs_f64(ms / 1000.0)) => Ok("null".into()),
        }
    }

    async fn run(&self, method: String, args: String) -> Result<String, String> {
        let registry = self.env.registry.clone();
        let found = registry.find(&method);
        let seq = {
            let mut log = self.log.lock().unwrap();
            if log.is_sealed() {
                return Err(host_failure(
                    HostErrorCode::BadRequest,
                    "the script has finished",
                ));
            }
            log.begin(&method, found.map(|m| m.risk))
        };
        self.running.send_modify(|n| *n += 1);
        let result = self.call(seq, &method, found, &args).await;
        if self.log.lock().unwrap().is_sealed() && result.is_ok() {
            self.late.lock().unwrap().insert(seq);
        }
        self.running.send_modify(|n| *n -= 1);
        result
    }

    fn finish(
        &self,
        seq: usize,
        known: &Known,
        outcome: QuickScriptHostCallOutcome,
        error: Option<&str>,
    ) {
        self.log
            .lock()
            .unwrap()
            .finish(seq, known, outcome, error.map(str::to_string));
    }

    async fn call(
        &self,
        seq: usize,
        name: &str,
        method: Option<&SdkMethod>,
        args: &str,
    ) -> Result<String, String> {
        use QuickScriptHostCallOutcome::{Completed, Denied, Failed};
        let none = Known::default();
        let unauthorized = self.unauthorized.lock().unwrap().clone();
        if let Some(message) = unauthorized {
            self.finish(seq, &none, Failed, Some(&message));
            return Err(host_failure(HostErrorCode::Unauthorized, &message));
        }
        let Some(method) = method else {
            let message = format!(
                "Unknown method '{name}'. Valid methods: {}.",
                self.env.registry.method_names().join(", ")
            );
            self.finish(seq, &none, Failed, Some(&message));
            return Err(host_failure(HostErrorCode::BadRequest, &message));
        };
        let args = match serde_json::from_str::<Value>(args) {
            Ok(Value::Array(args)) => args,
            _ => Vec::new(),
        };
        let mut prepared = match method.handler.prepare(args, &self.env).await {
            Ok(prepared) => prepared,
            Err(error) => {
                self.finish(seq, &none, Failed, Some(&error.message));
                // The declaration is help for the agent: once per method in a run.
                let first = self.taught.lock().unwrap().insert(name.to_string());
                let message = if first && error.teach {
                    format!(
                        "{} Declaration: {}",
                        error.message,
                        declaration_line(method)
                    )
                } else {
                    error.message.clone()
                };
                return Err(host_failure(error.code, &message));
            }
        };
        if let Err(message) = check_declared_risk(name, method.risk, &prepared.checks) {
            self.finish(seq, &none, Failed, Some(&message));
            return Err(host_failure(HostErrorCode::BadRequest, &message));
        }
        let targets: Vec<String> = prepared
            .checks
            .iter()
            .filter_map(|check| match check {
                NestedCheck::Operation(check) => Some(check.targets.clone()),
                NestedCheck::Direct(_) => None,
            })
            .flatten()
            .collect();
        // The first check names the call.
        let summary = prepared
            .checks
            .first()
            .map_or(prepared.resource.as_str(), NestedCheck::summary);
        let mut known = Known {
            authorized_as: match prepared.checks.first() {
                Some(NestedCheck::Direct(check)) => Some(check.tool_name.clone()),
                _ => None,
            },
            targets: Some(targets).filter(|t| !t.is_empty()),
            summary: Some(truncate(summary, 200)),
            edit: None,
        };
        self.log
            .lock()
            .unwrap()
            .started(seq, known.summary.as_deref().unwrap_or_default());

        let raw_write = prepared.checks.first().and_then(|check| match check {
            NestedCheck::Operation(check)
                if method.path == "request" && check.risk == MethodRisk::Destructive =>
            {
                Some(check.summary.clone())
            }
            _ => None,
        });
        for check in prepared.checks.drain(..) {
            let request = match check {
                NestedCheck::Operation(check) => NestedRequest::Operation {
                    operation: check.operation,
                    targets: check.targets,
                    risk: check.risk,
                },
                NestedCheck::Direct(check) => NestedRequest::Tool {
                    tool_name: check.tool_name,
                    args: check.args,
                },
            };
            if let Err(error) = self.authorizer.authorize(request).await {
                self.finish(seq, &known, Denied, Some(&error.message));
                return Err(host_failure(error.code, &error.message));
            }
        }
        let outcome = tokio::select! {
            () = self.env.cancel.cancelled() => Err(SdkError::new(
                HostErrorCode::BadRequest,
                "the script has finished",
            )),
            outcome = prepared.run => outcome,
        };
        known.edit = prepared.edit.get().cloned();
        match outcome {
            Ok(value) => {
                if let Some(summary) = raw_write
                    && !self.log.lock().unwrap().is_sealed()
                {
                    self.env.change(|changes| changes.raw.push(summary));
                }
                self.finish(seq, &known, Completed, None);
                Ok(value.to_string())
            }
            Err(error) if error.code == HostErrorCode::Unauthorized => {
                self.unauthorized
                    .lock()
                    .unwrap()
                    .get_or_insert_with(|| error.message.clone());
                self.finish(seq, &known, Failed, Some(&error.message));
                self.env.cancel.cancel();
                // A 401 ends the script: the call never returns to it, so no `catch`
                // runs before the sandbox is stopped.
                std::future::pending().await
            }
            Err(error) => {
                let message = failure_message(&error, &prepared.resource);
                self.finish(seq, &known, Failed, Some(&message));
                Err(host_failure(error.code, &message))
            }
        }
    }
}

#[async_trait]
impl HostCalls for Calls {
    async fn call(&self, _: u32, method: String, args: String) -> Result<String, String> {
        if method == SLEEP_METHOD {
            self.sleep(&args).await
        } else {
            self.run(method, args).await
        }
    }
}

/// A method must not be declared as less risky than the check it runs, or the scan
/// would under-report what the call does.
pub(crate) fn check_declared_risk(
    name: &str,
    declared: MethodRisk,
    checks: &[NestedCheck],
) -> Result<(), String> {
    use crate::script::ScriptRisk;
    for check in checks {
        // Direct tools are classified by the tool policy, at admission.
        let NestedCheck::Operation(check) = check else {
            continue;
        };
        let effective = ScriptRisk::from(check.risk);
        if declared == MethodRisk::None || !effective.within(ScriptRisk::from(declared)) {
            let declared = serde_json::to_value(declared).unwrap_or_default();
            return Err(format!(
                "Internal error: {name} declares risk \"{}\" but is authorized as {} with {} risk; fix the method's risk declaration.",
                declared.as_str().unwrap_or_default(),
                check.operation,
                effective.describe()
            ));
        }
    }
    Ok(())
}

static SCRIPT_FRAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"script\.ts:([0-9]+):[0-9]+").expect("pattern"));

/// Keeps the message and the stack frames that belong to the script.
fn script_error(raw: &str, code: &str) -> String {
    let last_line = code.split('\n').count();
    let kept: Vec<&str> = raw
        .split('\n')
        .filter(|line| {
            !line.contains("nerve:")
                && SCRIPT_FRAME
                    .captures(line)
                    .is_none_or(|frame| frame[1].parse::<usize>().is_ok_and(|n| n <= last_line))
        })
        .collect();
    nerve_compat::text::trim(&kept.join("\n")).to_string()
}

impl Executor {
    pub async fn run(&self, input: ScriptInput) -> Result<ScriptResult, ToolFailure> {
        let ScriptInput {
            arguments,
            host,
            authorizer,
            live,
            cancel,
        } = input;
        let code = arguments.code.as_str();
        // Cancelling the tool call or a 401 ends the whole script.
        let stop = cancel.child_token();
        let mut host = host;
        host.ports.authorizer = Some(authorizer.clone());
        let env = RunEnv::new(host, self.registry.clone(), stop.clone());
        let calls = Arc::new(Calls {
            env: env.clone(),
            authorizer,
            log: Mutex::new(CallLog::new(live)),
            unauthorized: Mutex::default(),
            taught: Mutex::default(),
            late: Mutex::default(),
            running: watch::Sender::new(0),
        });

        // The last expression is the script's result. A rewrite that does not compile is
        // dropped: a syntax error is raised before anything runs.
        let mut sources = result_expressions(code);
        sources.push(code.to_string());
        let mut outcome: Option<ScriptOutcome> = None;
        let mut captured = false;
        for source in &sources {
            let request = ScriptRequest {
                code: prelude::wrap(source),
                typescript: true,
                preludes: prelude::preludes(code, &self.registry, self.libraries.as_ref())
                    .map_err(ToolFailure)?,
                limits: ScriptLimits {
                    memory_bytes: SCRIPT_MEMORY_BYTES,
                    timeout: arguments.timeout(),
                    max_host_calls: SCRIPT_MAX_SDK_CALLS,
                    uncounted_host_methods: vec![SLEEP_METHOD.to_string()],
                    max_output_bytes: SCRIPT_OUTPUT_BYTES,
                },
            };
            let run = run_script(request, calls.clone(), stop.clone())
                .await
                .map_err(|error| match error {
                    ScriptError::Busy => ToolFailure(format!(
                        "{MAX_ACTIVE_SCRIPTS} scripts are already running, the most at once. This one did not start: run it again when one of them has finished."
                    )),
                    other => ToolFailure(other.to_string()),
                })?;
            captured = source != code;
            let did_not_compile = run.status == ScriptStatus::Failed
                && calls.log.lock().unwrap().len() == 0
                && run.output.is_empty()
                // Raised by the engine, or by type stripping before the engine started.
                && (run.error.as_deref().is_some_and(|e| e.starts_with("SyntaxError"))
                    || run.duration.is_zero());
            outcome = Some(run);
            if !did_not_compile {
                break;
            }
        }
        let outcome = outcome.ok_or_else(|| ToolFailure("The script did not run.".into()))?;
        Ok(self.result(code, captured, outcome, calls, stop).await)
    }

    async fn result(
        &self,
        code: &str,
        captured: bool,
        outcome: ScriptOutcome,
        calls: Arc<Calls>,
        stop: CancellationToken,
    ) -> ScriptResult {
        // Stop what the script left running, and let it settle before reading the report.
        let sealed = {
            let mut running = calls.running.subscribe();
            let sealed = calls.log.lock().unwrap().seal();
            stop.cancel();
            let _ = tokio::time::timeout(SETTLE_GRACE, running.wait_for(|n| *n == 0)).await;
            sealed
        };
        let env = &calls.env;
        let late: Vec<bool> = {
            let late = calls.late.lock().unwrap();
            (0..sealed.calls.len())
                .map(|seq| late.contains(&seq))
                .collect()
        };
        let unauthorized = calls.unauthorized.lock().unwrap().clone();

        // QuickJS reports some out-of-memory failures as a bare `null` exception.
        let memory_exceeded = outcome.status == ScriptStatus::Failed
            && outcome
                .error
                .as_deref()
                .is_some_and(|e| matches!(nerve_compat::text::trim(e), "" | "null"));
        let status = if unauthorized.is_some() {
            ScriptStatus::Failed
        } else if memory_exceeded {
            ScriptStatus::MemoryLimit
        } else {
            outcome.status
        };
        let error = unauthorized.or_else(|| {
            if memory_exceeded {
                Some(format!(
                    "script exceeded the {} MiB memory limit",
                    SCRIPT_MEMORY_BYTES / (1024 * 1024)
                ))
            } else {
                outcome
                    .error
                    .as_deref()
                    .filter(|e| !e.is_empty())
                    .map(|e| script_error(e, code))
            }
        });
        let exit_code = match status {
            ScriptStatus::Completed => 0,
            ScriptStatus::Failed => 1,
            ScriptStatus::TimedOut => 124,
            ScriptStatus::Cancelled => 130,
            ScriptStatus::MemoryLimit => 137,
        };
        let (changes, artifacts) = {
            let report = env.report.lock().unwrap();
            (report::reconcile(&report.changes), report.artifacts.clone())
        };
        let milliseconds = outcome.duration.as_secs_f64() * 1000.0;
        let output = nerve_compat::text::trim_end(&outcome.output).to_string();
        let shown = format!(
            "{}\n{}",
            outcome.output,
            error.as_deref().unwrap_or_default()
        );

        let mut parts = vec![output];
        if outcome.output_truncated {
            parts.push("[output truncated]".into());
        }
        parts.extend(error.clone());
        parts.extend(report::lines(&artifacts, &changes));
        parts.extend(sealed.outcome_lines(&late, status == ScriptStatus::Completed, &shown));
        parts.extend(report::footer(
            &sealed.calls,
            status.as_str(),
            exit_code,
            milliseconds,
        ));
        parts.retain(|part| !part.is_empty());
        let content = if parts.is_empty() {
            let why = if captured {
                "the last expression was undefined or empty"
            } else if mentions_return(code) {
                "nothing was printed or returned"
            } else {
                "the last statement is not an expression; return a value to print it"
            };
            format!("ok, no output ({why})")
        } else {
            parts.join("\n")
        };

        let mut extra = serde_json::Map::new();
        for (key, items) in [
            ("updated", &changes.updated),
            ("deleted", &changes.deleted),
            ("raw", &changes.raw),
        ] {
            if !items.is_empty() {
                extra.insert(key.into(), Value::from(items.clone()));
            }
        }
        // In `extra`, after the lists above: the stored order of the reference.
        let artifacts: Vec<QuickScriptArtifact> = artifacts
            .into_iter()
            .map(|a| QuickScriptArtifact {
                handle: a.handle,
                path: a.path.display().to_string(),
                bytes: a.bytes,
                media_type: a.media_type,
                width: a.size.map(|s| s.0),
                height: a.size.map(|s| s.1),
            })
            .collect();
        extra.insert("artifacts".into(), serde_json::json!(artifacts));
        // The content already carries the status line.
        extra.insert("processStatusIncluded".into(), Value::Bool(true));
        let details = QuickScriptResultDetails {
            status: match status {
                ScriptStatus::Completed => QuickScriptResultDetailsStatus::Completed,
                ScriptStatus::Failed => QuickScriptResultDetailsStatus::Failed,
                ScriptStatus::TimedOut => QuickScriptResultDetailsStatus::TimedOut,
                ScriptStatus::Cancelled => QuickScriptResultDetailsStatus::Cancelled,
                ScriptStatus::MemoryLimit => QuickScriptResultDetailsStatus::MemoryLimit,
            },
            error: error.filter(|e| !e.is_empty()),
            duration_ms: milliseconds.round(),
            memory_used_bytes: Some(outcome.memory_used_bytes as f64),
            output_truncated: Some(outcome.output_truncated),
            host_calls: sealed.calls,
            artifacts: None,
            created: Some(changes.created),
            extra,
        };
        ScriptResult {
            content,
            exit_code,
            details,
        }
    }
}

fn mentions_return(code: &str) -> bool {
    static RETURN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?-u:\b)return(?-u:\b)").expect("pattern"));
    RETURN.is_match(code)
}
