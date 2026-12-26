//! What the conversation engine asks of this crate: the tools of a turn (`TurnTools`) and
//! running them (`ForeignTools`).

use crate::catalog::Catalog;
use crate::host::{
    ErrorCode, Extension, ExtensionSession, ExtensionState, HostPorts, derive, namespaces,
    quick_script_definition, run_tool, tool_definition,
};
use crate::quick::{
    Availability, Executor, LibrarySources, NestedAuthorizer, Registry, RunEnv, RunHost,
    ScriptArguments, ScriptInput, description,
};
use crate::runtime::ports::RunPorts;
use crate::runtime::{RuntimeServices, handlers};
use async_trait::async_trait;
use nerve_config::ports::{PortError as ConfigError, ToolSpec, TurnToolSet, TurnToolsInput};
use nerve_contracts::ToolProgress;
use nerve_core::ports::{HostCall, PortError, PortResult, ToolOutcome};
use nerve_tools::catalog::ToolDefinition;
use nerve_tools::host::ForeignTools;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

/// The live rows of a script's calls, in the tool card's output.
const CALLS_STREAM: &str = "sdk_calls";

pub type ExtensionStates = Arc<dyn Fn(&str) -> Option<ExtensionState> + Send + Sync>;

/// What a project's extensions act through.
pub struct ScopeServices {
    pub ports: HostPorts,
    /// Whether an extension is on, and its effective settings.
    pub state: ExtensionStates,
    /// The project has MCP servers.
    pub mcp: bool,
}

pub struct TurnScope<'a> {
    pub project_dir: &'a Path,
    pub project_id: &'a str,
    pub conversation_id: Option<&'a str>,
    /// The extension resolution of the conversation.
    pub extensions: &'a Value,
    /// Its `mcpServers` switches, among the other settings.
    pub settings: Value,
}

pub struct CallServices {
    pub scope: ScopeServices,
    pub run_ports: RunPorts,
    pub authorizer: Arc<dyn NestedAuthorizer>,
}

/// Implemented by `nerve-server`.
#[async_trait]
pub trait ForeignHost: Send + Sync {
    async fn turn(&self, scope: TurnScope<'_>) -> Result<ScopeServices, String>;
    async fn call(&self, call: &HostCall, approved_by_user: bool) -> Result<CallServices, String>;
}

pub struct Engine {
    pub catalog: Arc<Catalog>,
    pub runtime: RuntimeServices,
    pub libraries: Arc<dyn LibrarySources>,
    pub host: Arc<dyn ForeignHost>,
}

/// What an account test found.
pub struct AccountTest {
    /// `verified`, `rejected`, `restricted`, `unreachable` or what the extension reports.
    pub status: String,
    pub message: Option<String>,
}

#[derive(Debug)]
pub enum AccountTestError {
    /// `ACCOUNT_NOT_TESTABLE`.
    NotTestable(String),
    /// `ACCOUNT_INCOMPLETE`.
    Incomplete(String),
    Failed(String),
}

/// The extensions of one call or turn, ready to run.
struct Scope {
    extensions: Vec<Arc<Extension>>,
    registry: Arc<Registry>,
    session: Arc<ExtensionSession>,
}

impl Engine {
    /// The registry of a project.
    pub async fn registry(&self, project_dir: Option<&Path>) -> Result<Arc<Registry>, String> {
        let extensions = self.catalog.compose(project_dir).await.extensions.clone();
        let limits: BTreeMap<String, u64> =
            extensions.iter().flat_map(|e| e.limits.clone()).collect();
        Registry::new(
            handlers(self.runtime.clone()),
            namespaces(&extensions),
            limits,
        )
        .map(Arc::new)
    }

    /// Runs the `test` of an account kind, with the account selected in the settings the
    /// extension sees. `account` is what the accounts port returns for it.
    pub async fn test_account(
        &self,
        extensions: &[Arc<Extension>],
        kind: &str,
        account: Value,
        mut ports: HostPorts,
    ) -> Result<AccountTest, AccountTestError> {
        let extension = extensions
            .iter()
            .find(|e| {
                e.accounts
                    .iter()
                    .any(|k| k.kind == kind && k.test.is_some())
            })
            .ok_or_else(|| {
                AccountTestError::NotTestable(format!(
                    "Accounts of kind '{kind}' cannot be tested."
                ))
            })?;
        let selecting: serde_json::Map<String, Value> = extension
            .settings
            .fields
            .iter()
            .filter_map(|(name, field)| {
                let field = serde_json::to_value(field).ok()?;
                let selects = field["kind"] == kind
                    || field["kind"]
                        .as_array()
                        .is_some_and(|kinds| kinds.iter().any(|k| k == kind));
                (field["type"] == "account" && selects)
                    .then(|| (name.to_string(), account["id"].clone()))
            })
            .collect();
        let id = extension.id.clone();
        ports.settings = Arc::new(move |asked: &str| {
            if asked == id {
                selecting.clone()
            } else {
                serde_json::Map::new()
            }
        });
        let registry = self
            .registry(None)
            .await
            .map_err(AccountTestError::Failed)?;
        let silent: crate::host::Progress = Arc::new(|_, _| false);
        let session = ExtensionSession::new(ports, self.runtime.web.clone(), silent);
        let host = RunHost {
            cwd: std::env::current_dir().unwrap_or_default(),
            conversation_dir: None,
            availability: BTreeMap::new(),
            ports: RunPorts {
                extension_host: Some(session.clone()),
                ..Default::default()
            },
        };
        let env = RunEnv::new(host, registry, CancellationToken::new());
        let context = session.context(extension, &env);
        let mut payload = serde_json::Map::new();
        payload.insert("kind".into(), kind.into());
        payload.insert("account".into(), account);
        let result = session
            .code(extension)
            .invoke("testAccount", payload, Some(&context), None)
            .await;
        session.dispose().await;
        let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        let with_fix = |message: String, fix: Option<String>| match fix {
            Some(fix) if !fix.is_empty() => format!("{message} {fix}"),
            _ => message,
        };
        match result {
            Ok(result) if result["ok"] == true => Ok(AccountTest {
                status: "verified".into(),
                message: result["message"]
                    .as_str()
                    .filter(|m| !m.is_empty())
                    .map(str::to_owned),
            }),
            Ok(result) => Ok(AccountTest {
                status: result["reason"].as_str().unwrap_or("rejected").to_owned(),
                message: Some(with_fix(
                    text(&result["message"]),
                    result["fix"].as_str().map(str::to_owned),
                )),
            }),
            Err(error) => match error.code {
                Some(ErrorCode::BadRequest) => Err(AccountTestError::Incomplete(error.message)),
                Some(code) => Ok(AccountTest {
                    status: match code {
                        ErrorCode::Unauthorized => "rejected",
                        ErrorCode::Forbidden => "restricted",
                        _ => "unreachable",
                    }
                    .into(),
                    message: Some(with_fix(error.message, error.fix)),
                }),
                None => Err(AccountTestError::Failed(error.message)),
            },
        }
    }

    async fn scope(
        &self,
        project_dir: &Path,
        ports: HostPorts,
        progress: crate::host::Progress,
    ) -> Result<Scope, String> {
        let session = ExtensionSession::new(ports, self.runtime.web.clone(), progress);
        session.record_failures(self.catalog.errors.clone());
        Ok(Scope {
            extensions: self
                .catalog
                .compose(Some(project_dir))
                .await
                .extensions
                .clone(),
            registry: self.registry(Some(project_dir)).await?,
            session,
        })
    }

    async fn availability(
        &self,
        scope: &Scope,
        services: &ScopeServices,
        host: RunHost,
        cancel: &CancellationToken,
    ) -> (
        BTreeMap<String, Availability>,
        BTreeMap<String, Availability>,
    ) {
        let env = RunEnv::new(host, scope.registry.clone(), cancel.clone());
        let state = &services.state;
        let derived = derive(
            &scope.extensions,
            |id| state(id),
            &services.ports,
            &env,
            &scope.session,
            true,
        )
        .await;
        (derived.namespaces, derived.tools)
    }

    async fn turn(&self, input: TurnToolsInput<'_>) -> Result<TurnToolSet, String> {
        let services = self
            .host
            .turn(TurnScope {
                project_dir: input.project_dir,
                project_id: input.project_id,
                conversation_id: input.conversation_id,
                extensions: input.extensions,
                settings: serde_json::to_value(input.settings).map_err(|e| e.to_string())?,
            })
            .await?;
        let silent: crate::host::Progress = Arc::new(|_, _| false);
        let scope = self
            .scope(input.project_dir, services.ports.clone(), silent)
            .await?;
        let host = RunHost {
            cwd: input.project_dir.to_owned(),
            conversation_dir: None,
            availability: BTreeMap::new(),
            ports: RunPorts {
                extension_host: Some(scope.session.clone()),
                ..Default::default()
            },
        };
        let cancel = CancellationToken::new();
        let (spaces, tools) = self.availability(&scope, &services, host, &cancel).await;
        scope.session.dispose().await;
        let mut configured: Vec<String> = spaces
            .iter()
            .filter(|(_, state)| state.configured)
            .map(|(id, _)| id.clone())
            .collect();
        if services.mcp {
            configured.push("mcp".into());
        }
        let spec = |definition: ToolDefinition, extension: Option<&str>| ToolSpec {
            parameters: serde_json::from_str(definition.parameters.get()).unwrap_or_default(),
            name: definition.name,
            label: definition.label,
            description: definition.description,
            extension_id: extension.map(str::to_owned),
        };
        let mut quick = spec(quick_script_definition()?, None);
        quick.description = description(&configured, &scope.registry)?;
        let mut definitions = vec![quick];
        let mut unavailable = Vec::new();
        for extension in &scope.extensions {
            for tool in &extension.tools {
                if tools.get(&tool.name).is_some_and(Availability::usable) {
                    definitions.push(spec(tool_definition(extension, tool)?, Some(&extension.id)));
                } else {
                    unavailable.push(tool.name.clone());
                }
            }
        }
        Ok(TurnToolSet {
            definitions,
            unavailable,
        })
    }

    async fn call(
        &self,
        name: &str,
        call: HostCall,
        cwd: &Path,
        approved_by_user: bool,
    ) -> Result<Value, String> {
        let services = self.host.call(&call, approved_by_user).await?;
        let output = call.progress.clone();
        let progress: crate::host::Progress = Arc::new(move |section, chunk| {
            if chunk.is_empty() {
                return false;
            }
            output(ToolProgress {
                chunk: chunk.to_owned(),
                stream: Some(section.to_owned()),
            });
            true
        });
        let project = Path::new(&call.project_dir);
        let scope = self
            .scope(project, services.scope.ports.clone(), progress.clone())
            .await?;
        let mut ports = services.run_ports;
        ports.extension_host = Some(scope.session.clone());
        ports.set_authorizer(services.authorizer.clone());
        let mut host = RunHost {
            cwd: cwd.to_owned(),
            conversation_dir: Some(call.conversation_dir.clone()),
            availability: BTreeMap::new(),
            ports,
        };
        let (spaces, tools) = self
            .availability(&scope, &services.scope, host.clone(), &call.cancel)
            .await;
        host.availability = spaces;
        let result = if name == "quick_script" {
            let arguments = ScriptArguments::parse(&call.args).map_err(|e| e.0);
            match arguments {
                Ok(arguments) => {
                    let live = call.progress.clone();
                    let executor = Executor {
                        registry: scope.registry.clone(),
                        libraries: self.libraries.clone(),
                    };
                    let input = ScriptInput {
                        arguments,
                        host,
                        authorizer: services.authorizer,
                        live: Box::new(move |event| {
                            if let Ok(line) = nerve_compat::json::stringify(&event) {
                                live(ToolProgress {
                                    chunk: format!("{line}\n"),
                                    stream: Some(CALLS_STREAM.to_owned()),
                                });
                            }
                        }),
                        cancel: call.cancel.clone(),
                    };
                    let run = executor.run(input).await.map_err(|e| e.0);
                    run.map(|run| {
                        json!({
                            "content": run.content,
                            "exitCode": run.exit_code,
                            "details": run.details,
                        })
                    })
                }
                Err(error) => Err(error),
            }
        } else {
            let found = scope.extensions.iter().find(|e| e.tool(name).is_some());
            match found {
                Some(extension) if tools.get(name).is_some_and(Availability::usable) => {
                    let env = RunEnv::new(host, scope.registry.clone(), call.cancel.clone());
                    run_tool(
                        extension,
                        name,
                        call.args.clone(),
                        &env,
                        &scope.registry,
                        &services.authorizer,
                    )
                    .await
                    .map_err(|e| e.message)
                }
                Some(extension) => Err(tools.get(name).map_or_else(
                    || format!("{name}: {} is not available", extension.name),
                    |state| format!("{name} is unavailable: {} {}", state.reason, state.fix),
                )),
                None => Err(format!("{name}: not available in this project")),
            }
        };
        scope.session.dispose().await;
        result
    }
}

#[async_trait]
impl nerve_config::ports::TurnTools for Engine {
    async fn tools(&self, input: TurnToolsInput<'_>) -> Result<TurnToolSet, ConfigError> {
        self.turn(input).await.map_err(ConfigError)
    }
}

#[async_trait]
impl ForeignTools for Engine {
    async fn run(
        &self,
        definition: Arc<ToolDefinition>,
        call: HostCall,
        cwd: &Path,
        approved_by_user: bool,
    ) -> PortResult<ToolOutcome> {
        let cancel = call.cancel.clone();
        self.call(&definition.name, call, cwd, approved_by_user)
            .await
            .map(|result| ToolOutcome::Completed { result })
            .map_err(|message| PortError {
                message,
                details: None,
                cancelled: cancel.is_cancelled(),
            })
    }
}

#[cfg(test)]
#[path = "tests/engine.rs"]
mod tests;
