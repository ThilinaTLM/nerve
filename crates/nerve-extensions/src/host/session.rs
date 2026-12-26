//! The extensions of one run: a runtime and a `ctx` per extension, and their namespaces as
//! `quick_script` sees them. Port of `tools/src/extension-host/from-definition.ts`.

use super::code::ExtensionCode;
use super::context::{CallName, Context, Progress};
use super::definition::Extension;
use super::error::ExtensionError;
use super::ports::HostPorts;
use crate::quick::{
    DirectCheck, DocTopic, ExtensionNamespace, Handler, HostErrorCode, Namespace,
    NamespaceConfiguration, NestedCheck, OperationCheck, PreparedCall, RunEnv, SdkError, SdkMethod,
};
use crate::runtime::WebServices;
use crate::script::MethodRisk;
use async_trait::async_trait;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// The code of an extension, as methods and tools call it.
pub struct ExtensionSession {
    ports: HostPorts,
    web: WebServices,
    progress: Progress,
    codes: Mutex<HashMap<String, Arc<ExtensionCode>>>,
    authorized_reads: Arc<Mutex<HashSet<PathBuf>>>,
    errors: std::sync::OnceLock<Arc<crate::catalog::ErrorLog>>,
}

impl ExtensionSession {
    pub fn new(ports: HostPorts, web: WebServices, progress: Progress) -> Arc<Self> {
        Arc::new(Self {
            ports,
            web,
            progress,
            codes: Mutex::default(),
            errors: std::sync::OnceLock::new(),
            authorized_reads: Arc::default(),
        })
    }

    /// Where failures of installed extensions are kept.
    pub fn record_failures(&self, log: Arc<crate::catalog::ErrorLog>) {
        let _ = self.errors.set(log);
    }

    pub(crate) fn code(&self, extension: &Arc<Extension>) -> Arc<ExtensionCode> {
        let mut codes = self.codes.lock().expect("codes");
        codes
            .entry(extension.id.clone())
            .or_insert_with(|| {
                let code = ExtensionCode::new(extension.clone());
                if let Some(log) = self.errors.get() {
                    let _ = code.errors.set(log.clone());
                }
                code
            })
            .clone()
    }

    pub(crate) fn context(&self, extension: &Arc<Extension>, env: &Arc<RunEnv>) -> Arc<Context> {
        Arc::new(Context {
            extension: extension.clone(),
            ports: self.ports.clone(),
            env: env.clone(),
            web: self.web.clone(),
            progress: self.progress.clone(),
            authorized_reads: self.authorized_reads.clone(),
        })
    }

    /// Opens the workspace files the checks declared to `ctx.artifacts.read`.
    fn allow_reads(&self, env: &RunEnv, checks: &[NestedCheck]) {
        let mut reads = self.authorized_reads.lock().expect("reads");
        for check in checks {
            if let NestedCheck::Direct(check) = check
                && check.tool_name == "read"
                && let Some(path) = check.args["path"].as_str()
            {
                reads.insert(nerve_tools::exec::path::resolve_tool_path(
                    &env.host.cwd,
                    path,
                ));
            }
        }
    }

    /// Ends the run's runtimes.
    pub async fn dispose(&self) {
        let codes: Vec<_> = self
            .codes
            .lock()
            .expect("codes")
            .drain()
            .map(|(_, code)| code)
            .collect();
        for code in codes {
            code.dispose().await;
        }
    }
}

/// What a method or a tool with code of its own is.
#[derive(Clone)]
pub(crate) enum Target {
    Method { namespace: String, path: String },
    Tool(String),
}

impl Target {
    fn wire(&self) -> Value {
        match self {
            Self::Method { namespace, path } => {
                json!({ "kind": "method", "namespace": namespace, "path": path })
            }
            Self::Tool(name) => json!({ "kind": "tool", "name": name }),
        }
    }
}

pub(crate) struct CodeHandler {
    pub(crate) extension: Arc<Extension>,
    pub(crate) target: Target,
    pub(crate) risk: MethodRisk,
}

fn payload(entries: impl IntoIterator<Item = (&'static str, Value)>) -> Map<String, Value> {
    entries
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect()
}

/// An authorization as the nested check: the operation defaults to the method's name, the
/// risk to its risk.
fn nested_check(authorization: &Value, operation: &str, risk: MethodRisk) -> NestedCheck {
    let summary = authorization["summary"].as_str().unwrap_or_default();
    if let Some(tool) = authorization["toolName"].as_str() {
        return NestedCheck::Direct(DirectCheck {
            tool_name: tool.to_owned(),
            args: authorization["args"].clone(),
            summary: summary.to_owned(),
        });
    }
    let targets = authorization["targets"].as_array().into_iter().flatten();
    NestedCheck::Operation(OperationCheck {
        operation: authorization["operation"]
            .as_str()
            .unwrap_or(operation)
            .to_owned(),
        targets: targets
            .map(|t| {
                let value = t.get("value").unwrap_or(t);
                value.as_str().unwrap_or_default().to_owned()
            })
            .collect(),
        risk: serde_json::from_value(authorization["risk"].clone()).unwrap_or(risk),
        summary: summary.to_owned(),
    })
}

fn assert_available(namespace: &str, env: &RunEnv) -> Result<(), SdkError> {
    let Some(state) = env.host.availability.get(namespace) else {
        return Ok(());
    };
    if state.usable() {
        return Ok(());
    }
    Err(SdkError::new(
        HostErrorCode::BadRequest,
        if state.available {
            format!(
                "{namespace} is not enabled. Ask the user to enable it in Settings → Extensions."
            )
        } else {
            format!("{namespace} is unavailable: {} {}", state.reason, state.fix)
        },
    ))
}

#[async_trait]
impl Handler for CodeHandler {
    async fn prepare(&self, args: Vec<Value>, env: &Arc<RunEnv>) -> Result<PreparedCall, SdkError> {
        let operation = match &self.target {
            Target::Method { namespace, path } => {
                assert_available(namespace, env)?;
                format!("{namespace}.{path}")
            }
            Target::Tool(name) => format!("{}.{name}", self.extension.id),
        };
        let session = env.host.ports.extension_host.clone();
        // The script scan parses and authorizes outside a run.
        let code = match &session {
            Some(session) => session.code(&self.extension),
            None => ExtensionCode::new(self.extension.clone()),
        };
        let target = self.target.wire();
        let given = payload([("target", target.clone()), ("args", Value::Array(args))]);
        let input = code.invoke("parse", given, None, None).await?;
        let given = payload([("target", target.clone()), ("input", input.clone())]);
        let authorized = code.invoke("authorize", given.clone(), None, None).await?;
        let mut checks: Vec<NestedCheck> = authorized
            .as_array()
            .into_iter()
            .flatten()
            .map(|one| nested_check(one, &operation, self.risk))
            .collect();
        // Operation checks first (they name the call).
        checks.sort_by_key(|check| !matches!(check, NestedCheck::Operation(_)));
        let named = match &self.target {
            Target::Method { .. } => code.invoke("resource", given, None, None).await?,
            Target::Tool(_) => Value::Null,
        };
        let resource = match named.as_str() {
            Some(resource) => resource.to_owned(),
            None => match checks.first() {
                Some(NestedCheck::Operation(check)) => check.summary.clone(),
                Some(NestedCheck::Direct(check)) => check.summary.clone(),
                None => String::new(),
            },
        };
        if session.is_none() {
            code.dispose().await;
        }
        let extension = self.extension.clone();
        let declared = checks.clone();
        let call = CallName {
            name: operation,
            risk: self.risk,
        };
        let env = env.clone();
        let run = Box::pin(async move {
            let Some(session) = session else {
                return Err(SdkError::new(
                    HostErrorCode::ServerError,
                    "Extensions are not available in this context.",
                ));
            };
            session.allow_reads(&env, &declared);
            let context = session.context(&extension, &env);
            let given = payload([("target", target), ("input", input)]);
            let code = session.code(&extension);
            Ok(code
                .invoke("run", given, Some(&context), Some(call))
                .await?)
        });
        Ok(PreparedCall {
            checks,
            resource,
            run,
            edit: Default::default(),
        })
    }
}

struct Configuration {
    extension: Arc<Extension>,
    namespace: String,
}

#[async_trait]
impl NamespaceConfiguration for Configuration {
    async fn read(&self, env: &RunEnv) -> Option<String> {
        let session = env.host.ports.extension_host.clone()?;
        // The hook reads settings and accounts only; it needs no run state of its own.
        let env = RunEnv::new(env.host.clone(), env.registry.clone(), env.cancel.clone());
        let context = session.context(&self.extension, &env);
        let given = payload([("namespace", self.namespace.clone().into())]);
        let code = session.code(&self.extension);
        let line = code.invoke("configuration", given, Some(&context), None);
        line.await.ok()?.as_str().map(str::to_owned)
    }
}

/// The namespaces of `extensions` for [`crate::quick::Registry::new`].
pub fn namespaces(extensions: &[Arc<Extension>]) -> Vec<Namespace> {
    let mut all = Vec::new();
    for extension in extensions {
        for data in &extension.namespaces {
            let methods = data.specs().into_iter().map(|spec| {
                let handler: Arc<dyn Handler> = Arc::new(CodeHandler {
                    extension: extension.clone(),
                    target: Target::Method {
                        namespace: data.id.clone(),
                        path: spec.path.clone(),
                    },
                    risk: spec.risk.unwrap_or(MethodRisk::Destructive),
                });
                SdkMethod::new(&data.id, spec, handler)
            });
            let docs = data.docs.iter().map(|doc| DocTopic {
                id: doc.id.clone(),
                when_to_read: doc.when_to_read.clone(),
                file: doc.file.clone(),
                text: extension.docs.get(&doc.file).cloned().unwrap_or_default(),
            });
            all.push(Namespace {
                id: data.id.clone(),
                summary: data.summary.clone(),
                rules: data.rules.clone(),
                types: data.types.clone(),
                docs: docs.collect(),
                callable: None,
                listed_when_configured: false,
                methods: methods.collect(),
                extension: Some(ExtensionNamespace {
                    id: extension.id.clone(),
                    name: extension.name.clone(),
                    source: (!extension.builtin()).then(|| extension.source.to_owned()),
                }),
                helpers: extension.prelude.clone(),
                configuration: data.configuration.then(|| {
                    Arc::new(Configuration {
                        extension: extension.clone(),
                        namespace: data.id.clone(),
                    }) as Arc<dyn NamespaceConfiguration>
                }),
            });
        }
    }
    all
}

impl From<ExtensionError> for crate::quick::ToolFailure {
    fn from(error: ExtensionError) -> Self {
        Self(error.message)
    }
}

#[cfg(test)]
#[path = "tests/session.rs"]
mod tests;
