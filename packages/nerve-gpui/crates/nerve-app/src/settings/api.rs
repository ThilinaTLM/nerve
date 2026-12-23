//! The daemon operations Settings calls, behind a trait so tests can see
//! which scope every request names and hold replies back.

use std::rc::Rc;

use futures::future::{FutureExt as _, LocalBoxFuture};
use gpui::{App, BackgroundExecutor, Entity, Global};
use nerve_client::contracts::Operation;
use nerve_client::contracts::operations::{
    AccountsClearCredentials, AccountsDelete, AccountsDuplicate, AccountsHealthList, AccountsList,
    AccountsMove, AccountsSave, AccountsSignIn, AccountsTest, AgentConfigurationGet,
    AgentConfigurationReload, AgentConfigurationRepairApply, AgentConfigurationRepairPreview,
    AgentConfigurationSave, AgentProfilesList, AgentProfilesRead, AgentProfilesReset,
    AgentProfilesSave, ApplicationConfigurationGet, ApplicationConfigurationUpdate,
    AuthProvidersList, BackgroundJobsList, BackgroundJobsRunNow, ConfigurationDecide,
    ConfigurationReview, ConversationDefaultsGet, ConversationDefaultsSave, ConversationTitlesTest,
    ExtensionsGet, ExtensionsReload, ExtensionsReset, ExtensionsSave, ExtensionsTrustProject,
    ExtensionsUiContributions, MaintenanceCancel, MaintenanceGet, McpServersDisconnect,
    McpServersList, McpServersRemove, McpServersSave, McpServersTest, ModelList, PacksCancel,
    PacksInstall, PacksList, PacksRemove, PermissionConfigurationGet, PermissionRuleDelete,
    PermissionRuleSave, PermissionRuleSetList, PromptSuggestionCreate,
    PromptSuggestionEnabledUpdate, PromptSuggestionProjectFileTrust, PromptSuggestionStatusesList,
    ProviderCatalogCustomDelete, ProviderCatalogCustomUpsert, ProviderCatalogGet,
    ProviderCatalogModelDelete, ProviderCatalogModelUpsert, SettingsGet, SettingsUpdate, SkillList,
    SpeechStatus, SpeechUnload, StatusLatestReleaseGet, StorageCleanup, StorageUsageGet, ToolList,
    TranscriptionStatus, TranscriptionUnload,
};
use nerve_client::{Client, DaemonTarget};
use serde_json::Value;

use super::remote::model::describe_error;
use crate::hub::{DaemonAccess, Hub};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    AgentGet,
    AgentSave,
    AgentReload,
    DefaultsGet,
    DefaultsSave,
    Review,
    Decide,
    SettingsGet,
    SettingsUpdate,
    ModelList,
    RuleSetList,
    ProfilesList,
    ProfilesRead,
    ProfilesSave,
    ProfilesReset,
    RepairPreview,
    RepairApply,
    SuggestionStatuses,
    SuggestionTrustFile,
    SuggestionEnable,
    SuggestionCreate,
    ProvidersList,
    SkillList,
    ToolList,
    ExtensionsGet,
    AccountsList,
    McpList,
    McpSave,
    McpRemove,
    McpTest,
    McpDisconnect,
    PermissionGet,
    PermissionSave,
    PermissionDelete,
    ExtensionsSave,
    ExtensionsReset,
    ExtensionsTrust,
    ExtensionsReload,
    AccountsSave,
    AccountsDelete,
    AccountsSignIn,
    AccountsTest,
    AccountsHealth,
    AccountsMove,
    AccountsDuplicate,
    AccountsClear,
    CatalogGet,
    CustomProviderSave,
    CustomProviderDelete,
    ModelSave,
    ModelDelete,
    /// A provider's subscription sign-in, API key and removal (HTTP routes).
    ProviderSignIn,
    ProviderKeySet,
    ProviderForget,
    /// The sign-in routes are HTTP, not protocol operations: the key secrets
    /// are encrypted with, and one flow by `flowId`.
    CredentialKey,
    FlowGet,
    FlowRespond,
    FlowCancel,
    StorageUsage,
    StorageCleanup,
    MaintenanceGet,
    MaintenanceCancel,
    ApplicationConfigurationGet,
    ApplicationConfigurationUpdate,
    /// The daemon's status (its tunnel state), over HTTP.
    Status,
    /// An `/api/access` route: `{ verb, path, body }`.
    Access,
    /// Dictation and Read aloud: local models and their engines.
    JobsList,
    JobsRun,
    LatestRelease,
    PacksList,
    PacksInstall,
    PacksCancel,
    PacksRemove,
    TranscriptionStatus,
    TranscriptionUnload,
    SpeechStatus,
    SpeechUnload,
    /// The pages enabled extensions add to a project.
    ExtensionPages,
    /// Asks the title model for a title of a built-in sample prompt.
    TitlesTest,
}

pub type Reply = LocalBoxFuture<'static, Result<Value, String>>;

pub trait SettingsApi {
    fn call(&self, method: Method, params: Value) -> Reply;
}

struct DaemonApi {
    conversations: Client,
    workbench: Client,
    daemon: DaemonTarget,
    background: BackgroundExecutor,
}

impl DaemonApi {
    /// An HTTP route, off the UI thread.
    fn http<F>(&self, call: impl FnOnce(DaemonTarget) -> F) -> Reply
    where
        F: Future<Output = anyhow::Result<Value>> + Send + 'static,
    {
        let call = call(self.daemon.clone());
        self.background
            .spawn(async move { call.await.map_err(|e| e.to_string()) })
            .boxed_local()
    }
}

/// An access route's refusal reads as the page's own words for its code.
async fn access(daemon: &DaemonTarget, params: &Value) -> anyhow::Result<Value> {
    let (verb, path) = (text(params, "verb"), text(params, "path"));
    let reply = nerve_client::access_request(daemon, &verb, &path, &params["body"]).await;
    reply.map_err(
        |error| match error.downcast_ref::<nerve_client::HttpError>() {
            Some(http) => anyhow::anyhow!(describe_error(http.code.as_deref(), &http.message)),
            None => error,
        },
    )
}

fn text(params: &Value, key: &str) -> String {
    params[key].as_str().unwrap_or_default().to_string()
}

fn send<O: Operation>(client: &Client, params: Value) -> Reply {
    let client = client.clone();
    async move {
        client
            .request_json::<O>(params)
            .await
            .map_err(|e| e.to_string())
    }
    .boxed_local()
}

impl SettingsApi for DaemonApi {
    fn call(&self, method: Method, params: Value) -> Reply {
        let (conversations, workbench) = (&self.conversations, &self.workbench);
        match method {
            Method::AgentGet => send::<AgentConfigurationGet>(conversations, params),
            Method::AgentSave => send::<AgentConfigurationSave>(conversations, params),
            Method::AgentReload => send::<AgentConfigurationReload>(workbench, params),
            Method::DefaultsGet => send::<ConversationDefaultsGet>(conversations, params),
            Method::DefaultsSave => send::<ConversationDefaultsSave>(conversations, params),
            Method::Review => send::<ConfigurationReview>(conversations, params),
            Method::Decide => send::<ConfigurationDecide>(conversations, params),
            Method::SettingsGet => send::<SettingsGet>(workbench, params),
            Method::SettingsUpdate => send::<SettingsUpdate>(workbench, params),
            Method::ModelList => send::<ModelList>(conversations, params),
            Method::RuleSetList => send::<PermissionRuleSetList>(conversations, params),
            Method::ProfilesList => send::<AgentProfilesList>(workbench, params),
            Method::ProfilesRead => send::<AgentProfilesRead>(workbench, params),
            Method::ProfilesSave => send::<AgentProfilesSave>(workbench, params),
            Method::ProfilesReset => send::<AgentProfilesReset>(workbench, params),
            Method::RepairPreview => send::<AgentConfigurationRepairPreview>(workbench, params),
            Method::RepairApply => send::<AgentConfigurationRepairApply>(workbench, params),
            Method::SuggestionStatuses => send::<PromptSuggestionStatusesList>(workbench, params),
            Method::SuggestionTrustFile => {
                send::<PromptSuggestionProjectFileTrust>(workbench, params)
            }
            Method::SuggestionEnable => send::<PromptSuggestionEnabledUpdate>(workbench, params),
            Method::SuggestionCreate => send::<PromptSuggestionCreate>(workbench, params),
            Method::ProvidersList => send::<AuthProvidersList>(workbench, params),
            Method::SkillList => send::<SkillList>(conversations, params),
            Method::ToolList => send::<ToolList>(conversations, params),
            Method::ExtensionsGet => send::<ExtensionsGet>(workbench, params),
            Method::AccountsList => send::<AccountsList>(workbench, params),
            Method::McpList => send::<McpServersList>(workbench, params),
            Method::McpSave => send::<McpServersSave>(workbench, params),
            Method::McpRemove => send::<McpServersRemove>(workbench, params),
            Method::McpTest => send::<McpServersTest>(workbench, params),
            Method::McpDisconnect => send::<McpServersDisconnect>(workbench, params),
            Method::PermissionGet => send::<PermissionConfigurationGet>(conversations, params),
            Method::PermissionSave => send::<PermissionRuleSave>(conversations, params),
            Method::PermissionDelete => send::<PermissionRuleDelete>(conversations, params),
            Method::ExtensionsSave => send::<ExtensionsSave>(workbench, params),
            Method::ExtensionsReset => send::<ExtensionsReset>(workbench, params),
            Method::ExtensionsTrust => send::<ExtensionsTrustProject>(workbench, params),
            Method::ExtensionsReload => send::<ExtensionsReload>(workbench, params),
            Method::AccountsSave => send::<AccountsSave>(workbench, params),
            Method::AccountsDelete => send::<AccountsDelete>(workbench, params),
            Method::AccountsSignIn => send::<AccountsSignIn>(workbench, params),
            Method::AccountsTest => send::<AccountsTest>(workbench, params),
            Method::TitlesTest => send::<ConversationTitlesTest>(workbench, params),
            Method::ExtensionPages => send::<ExtensionsUiContributions>(workbench, params),
            Method::AccountsHealth => send::<AccountsHealthList>(workbench, params),
            Method::AccountsMove => send::<AccountsMove>(workbench, params),
            Method::AccountsDuplicate => send::<AccountsDuplicate>(workbench, params),
            Method::AccountsClear => send::<AccountsClearCredentials>(workbench, params),
            Method::CatalogGet => send::<ProviderCatalogGet>(workbench, params),
            Method::CustomProviderSave => send::<ProviderCatalogCustomUpsert>(workbench, params),
            Method::CustomProviderDelete => send::<ProviderCatalogCustomDelete>(workbench, params),
            Method::ModelSave => send::<ProviderCatalogModelUpsert>(workbench, params),
            Method::ModelDelete => send::<ProviderCatalogModelDelete>(workbench, params),
            Method::ProviderSignIn => self.http(|d| async move {
                let flow =
                    nerve_client::start_provider_sign_in(&d, &text(&params, "provider")).await?;
                Ok(serde_json::json!({ "flow": flow }))
            }),
            Method::ProviderKeySet => self.http(|d| async move {
                let provider = text(&params, "provider");
                nerve_client::set_provider_api_key(&d, &provider, &params["encryptedApiKey"])
                    .await?;
                Ok(Value::Null)
            }),
            Method::ProviderForget => self.http(|d| async move {
                nerve_client::delete_provider_credential(&d, &text(&params, "provider")).await?;
                Ok(Value::Null)
            }),
            Method::StorageUsage => send::<StorageUsageGet>(workbench, params),
            Method::StorageCleanup => send::<StorageCleanup>(workbench, params),
            Method::MaintenanceGet => send::<MaintenanceGet>(workbench, params),
            Method::MaintenanceCancel => send::<MaintenanceCancel>(workbench, params),
            Method::ApplicationConfigurationGet => {
                send::<ApplicationConfigurationGet>(workbench, params)
            }
            Method::ApplicationConfigurationUpdate => {
                send::<ApplicationConfigurationUpdate>(workbench, params)
            }
            Method::Status => self.http(|daemon| async move {
                let mut status = serde_json::to_value(nerve_client::get_status(&daemon).await?)?;
                status["origin"] = nerve_client::daemon_origin(&daemon)?.into();
                Ok(status)
            }),
            Method::Access => self.http(|daemon| async move { access(&daemon, &params).await }),
            Method::JobsList => send::<BackgroundJobsList>(workbench, params),
            Method::JobsRun => send::<BackgroundJobsRunNow>(workbench, params),
            Method::LatestRelease => send::<StatusLatestReleaseGet>(workbench, params),
            Method::PacksList => send::<PacksList>(workbench, params),
            Method::PacksInstall => send::<PacksInstall>(workbench, params),
            Method::PacksCancel => send::<PacksCancel>(workbench, params),
            Method::PacksRemove => send::<PacksRemove>(workbench, params),
            Method::TranscriptionStatus => send::<TranscriptionStatus>(workbench, params),
            Method::TranscriptionUnload => send::<TranscriptionUnload>(workbench, params),
            Method::SpeechStatus => send::<SpeechStatus>(workbench, params),
            Method::SpeechUnload => send::<SpeechUnload>(workbench, params),
            Method::CredentialKey => self.http(|daemon| async move {
                let key = nerve_client::get_credential_key(&daemon).await?;
                Ok(serde_json::to_value(key)?)
            }),
            Method::FlowGet => self.http(|d| async move {
                nerve_client::get_sign_in_flow(&d, &text(&params, "flowId")).await
            }),
            Method::FlowRespond => self.http(|d| async move {
                nerve_client::respond_sign_in_flow(
                    &d,
                    &text(&params, "flowId"),
                    &params["response"],
                )
                .await
            }),
            Method::FlowCancel => self.http(|d| async move {
                nerve_client::cancel_sign_in_flow(&d, &text(&params, "flowId")).await
            }),
        }
    }
}

/// Replaces the daemon in tests.
pub struct ApiOverride(pub Rc<dyn SettingsApi>);

impl Global for ApiOverride {}

pub fn daemon_api(hub: &Entity<Hub>, cx: &App) -> Rc<dyn SettingsApi> {
    if let Some(api) = cx.try_global::<ApiOverride>() {
        return api.0.clone();
    }
    let hub = hub.read(cx);
    Rc::new(DaemonApi {
        conversations: hub.client(),
        workbench: hub.workbench.clone(),
        daemon: cx.global::<DaemonAccess>().target.clone(),
        background: cx.background_executor().clone(),
    })
}

#[cfg(test)]
#[path = "tests/fake_api.rs"]
pub mod fake;
