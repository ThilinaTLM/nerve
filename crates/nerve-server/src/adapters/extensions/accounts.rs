//! Accounts as extension code uses them, and what `nerve-pi`'s accounts service asks of the
//! extensions: their account kinds, platform uses and connection tests. Port of
//! `core-host/extensions/extension-ports.ts`.

use std::collections::HashSet;
use std::sync::Arc;

use async_trait::async_trait;
use nerve_config::extensions::{Context, ExtensionSettings, UpTo, validate_field};
use nerve_config::ports::ProjectLookup;
use nerve_contracts::AccountKind;
use nerve_extensions::catalog::Catalog;
use nerve_extensions::engine::{AccountTestError, Engine};
use nerve_extensions::host::{
    AccountSelection, Application, ApplyInput, CredentialState, ErrorCode, ExtensionAccounts,
    ExtensionError, HostPorts,
};
use nerve_pi::accounts::health::{AccountTests, TestResult};
use nerve_pi::accounts::levels::AccountDefinition;
use nerve_pi::accounts::provider::{ApplyRequest, CredentialCode};
use nerve_pi::accounts::service::{AccountError, AccountHost, AccountRecord, AccountsService};
use nerve_pi::accounts::uses::PlatformUseInputs;
use nerve_pi::accounts::vault::AccountState;
use nerve_pi::ports::PortFuture;
use nerve_storage::db::Db;
use serde_json::{Map, Value};

use crate::adapters::facts::Facts;
use crate::ws::hub::Hub;

fn state(state: AccountState) -> CredentialState {
    match state {
        AccountState::Ready => CredentialState::Ready,
        AccountState::NeedsSignIn => CredentialState::NeedsSignIn,
        AccountState::Failed | AccountState::Unreachable => CredentialState::Failed,
        AccountState::Unavailable => CredentialState::Unavailable,
    }
}

/// The accounts one resolution at a project reads, the level rule of each selection applied.
pub struct Accounts {
    pub service: Arc<AccountsService>,
    pub project_id: Option<String>,
    pub resolution: Arc<Value>,
}

impl Accounts {
    fn reader(&self) -> nerve_pi::accounts::service::AccountsReader<'_> {
        self.service.reader(self.project_id.as_deref())
    }
}

#[async_trait]
impl ExtensionAccounts for Accounts {
    async fn get(&self, kind: &str, id: &str, selection: AccountSelection<'_>) -> Option<Value> {
        // A value saved at user scope can select user-level accounts only.
        let field =
            &self.resolution["extensions"][selection.extension_id]["fields"][selection.field];
        let user_level_only = field["source"]["layer"] == "user";
        match self.reader().get(kind, id, user_level_only).await {
            Ok(record) => serde_json::to_value(record?).ok(),
            Err(error) => {
                tracing::warn!(%error, "an account cannot be read");
                None
            }
        }
    }

    async fn state(&self, kind: &str, id: &str) -> CredentialState {
        self.reader()
            .state(kind, id)
            .await
            .map_or(CredentialState::Failed, state)
    }

    async fn problem(&self, kind: &str, id: &str) -> Option<String> {
        self.reader().problem(kind, id).await.ok().flatten()
    }

    async fn apply(
        &self,
        kind: &str,
        id: &str,
        request: ApplyInput,
    ) -> Result<Application, ExtensionError> {
        let failed = |message: String| ExtensionError::new(ErrorCode::ServerError, message);
        let url = url::Url::parse(&request.url).map_err(|error| failed(error.to_string()))?;
        let request = ApplyRequest {
            method: request.method,
            url,
            headers: request.headers,
            streamed: request.body.as_ref().is_some_and(|body| body.streamed),
            body: request.body.map(|body| body.bytes),
        };
        let applied = self
            .reader()
            .apply(kind, id, &request)
            .await
            .map_err(|error| failed(error.to_string()))?;
        Ok(match applied {
            Ok(applied) => Application::Applied {
                headers: applied.headers,
                query: applied.query,
            },
            Err(AccountState::Unreachable) => Application::Unreachable,
            Err(refused) => Application::Refused(state(refused)),
        })
    }

    async fn refresh_after_rejection(&self, kind: &str, id: &str, started_at_ms: i64) -> bool {
        self.reader()
            .refresh_after_rejection(kind, id, started_at_ms)
            .await
            .unwrap_or(false)
    }

    fn platform_kinds(&self, platform: &str) -> Vec<AccountKind> {
        self.reader()
            .platform_kinds(platform)
            .into_iter()
            .filter_map(|kind| serde_json::from_value((*kind).clone()).ok())
            .collect()
    }
}

/// The account kinds and platform uses of the loaded extensions.
pub struct Kinds {
    pub catalog: Arc<Catalog>,
    pub settings: ExtensionSettings,
    pub facts: Arc<Facts>,
    pub db: Db,
}

impl AccountHost for Kinds {
    fn definitions(&self) -> Vec<AccountDefinition> {
        let projects = self.facts.projects();
        let mut definitions = Vec::new();
        for source in self.catalog.account_sources() {
            let project_id = match &source.project_dir {
                None => None,
                Some(dir) => {
                    let found = projects
                        .iter()
                        .find(|p| p.directory.trim_end_matches('/') == dir.as_str());
                    // A folder that is no project any more defines nothing.
                    let Some(project) = found else { continue };
                    Some(project.id.clone())
                }
            };
            let credentials = source.credentials.map(|code| {
                Arc::new(CredentialCode {
                    extension_id: source.extension.id.clone(),
                    bundle: code.bundle,
                    sha256: code.sha256,
                    operations: code.operations,
                })
            });
            for kind in &source.extension.accounts {
                let Ok(value) = serde_json::to_value(kind) else {
                    continue;
                };
                let extension = kind
                    .provider
                    .as_ref()
                    .and_then(|p| serde_json::to_value(p).ok())
                    .is_some_and(|p| p == "extension");
                definitions.push(AccountDefinition {
                    kind: Arc::new(value),
                    project_id: project_id.clone(),
                    credentials: credentials.clone().filter(|_| extension),
                });
            }
        }
        definitions
    }

    fn project_exists<'a>(&'a self, project_id: &'a str) -> PortFuture<'a, bool> {
        Box::pin(async move {
            if let Err(error) = self.facts.refresh().await {
                tracing::warn!(error = %error.0, "cannot read the projects");
            }
            self.facts.project(project_id).is_some()
        })
    }

    fn extension_of_kind(&self, kind: &str) -> Option<String> {
        let known = self.catalog.known();
        let named = known.iter().filter(|e| !e.name.is_empty());
        prefix_owner(kind, named.map(|e| (e.id.as_str(), e.name.as_str()))).map(str::to_owned)
    }

    fn validate_field(&self, field: &Value, value: &Value) -> Result<Value, String> {
        validate_field(field, value)
    }
}

/// The name of the extension that defines `kind`: the one whose id the kind starts with
/// (installed extensions prefix their kinds with their id), the longest first. A kind an
/// extension no longer declares is still named.
fn prefix_owner<'a>(
    kind: &str,
    extensions: impl Iterator<Item = (&'a str, &'a str)>,
) -> Option<&'a str> {
    let prefixes = |id: &str| {
        let rest = kind.strip_prefix(id);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
    };
    let matching = extensions.filter(|(id, _)| prefixes(id));
    // The first of equally long ids wins.
    let found = matching.reduce(|best, next| {
        if next.0.len() > best.0.len() {
            next
        } else {
            best
        }
    });
    found.map(|(_, name)| name)
}

impl PlatformUseInputs for Kinds {
    fn uses(&self) -> Vec<Value> {
        let mut uses = Vec::new();
        for extension in self.catalog.known() {
            for declared in &extension.uses {
                if let Ok(Value::Object(mut declared)) = serde_json::to_value(declared) {
                    declared.insert("extensionId".into(), extension.id.clone().into());
                    uses.push(Value::Object(declared));
                }
            }
        }
        uses
    }

    fn enabled<'a>(
        &'a self,
        project_id: Option<&'a str>,
    ) -> PortFuture<'a, Result<HashSet<String>, String>> {
        Box::pin(async move {
            let context = Context {
                child: false,
                project_id: project_id.map(str::to_owned),
                conversation_id: None,
                applied_profile: None,
            };
            let up_to = if project_id.is_some() {
                UpTo::Project
            } else {
                UpTo::User
            };
            // Settings that cannot be read enable nothing: accounts keep their own scopes.
            Ok(match self.settings.resolve(&context, up_to).await {
                Ok(resolution) => resolution
                    .extensions
                    .into_iter()
                    .filter(|(_, extension)| extension.enabled)
                    .map(|(id, _)| id)
                    .collect(),
                Err(_) => HashSet::new(),
            })
        })
    }

    fn levels(&self) -> PortFuture<'_, Result<Vec<String>, String>> {
        Box::pin(async move {
            self.db
                .call(|session| {
                    let mut statement = session.conn().prepare(
                        "SELECT DISTINCT project_id FROM account WHERE project_id IS NOT NULL",
                    )?;
                    let ids = statement
                        .query_map([], |row| row.get::<_, String>(0))?
                        .collect::<Result<Vec<_>, _>>()?;
                    Ok::<_, nerve_config::ConfigError>(ids)
                })
                .await
                .map_err(|error| error.to_string())
        })
    }
}

/// Connection tests run the account kind's own `test`.
pub struct Tests {
    pub engine: Arc<Engine>,
    pub service: std::sync::OnceLock<Arc<AccountsService>>,
    pub hub: Arc<Hub>,
}

impl Tests {
    async fn run(&self, account: &AccountRecord) -> Result<TestResult, AccountError> {
        let rejected = |status, code, message: String| AccountError::Rejected {
            status,
            code,
            message,
        };
        let internal = |message| rejected(500, "INTERNAL_ERROR", message);
        let service = self
            .service
            .get()
            .ok_or_else(|| internal("The accounts are not ready yet.".to_owned()))?;
        let extensions = self.engine.catalog.compose(None).await.extensions.clone();
        let ports = HostPorts {
            settings: Arc::new(|_| Map::new()),
            accounts: Arc::new(Accounts {
                service: service.clone(),
                project_id: account.project_id.clone(),
                resolution: Arc::default(),
            }),
            models: None,
            store: None,
        };
        let shaped = serde_json::to_value(account).map_err(|error| internal(error.to_string()))?;
        match self
            .engine
            .test_account(&extensions, &account.kind, shaped, ports)
            .await
        {
            Ok(outcome) => Ok(TestResult {
                status: outcome.status,
                message: outcome.message,
            }),
            Err(AccountTestError::NotTestable(message)) => {
                Err(rejected(400, "ACCOUNT_NOT_TESTABLE", message))
            }
            Err(AccountTestError::Incomplete(message)) => {
                Err(rejected(400, "ACCOUNT_INCOMPLETE", message))
            }
            Err(AccountTestError::Failed(message)) => Err(internal(message)),
        }
    }
}

impl AccountTests for Tests {
    fn test<'a>(
        &'a self,
        account: &'a AccountRecord,
    ) -> PortFuture<'a, Result<TestResult, AccountError>> {
        Box::pin(self.run(account))
    }

    fn publish<'a>(&'a self, kind: &'a str, account_id: &'a str) -> PortFuture<'a, ()> {
        Box::pin(async move {
            let data = serde_json::json!({ "kind": kind, "accountId": account_id });
            nerve_protocol::ports::NoticeSink::publish(self.hub.as_ref(), "accounts.changed", data);
        })
    }
}

#[cfg(test)]
#[path = "tests/accounts.rs"]
mod tests;
