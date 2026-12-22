//! The daemon operations Settings calls, behind a trait so tests can see
//! which scope every request names and hold replies back.

use std::rc::Rc;

use futures::future::{FutureExt as _, LocalBoxFuture};
use gpui::{App, BackgroundExecutor, Entity, Global};
use nerve_client::contracts::Operation;
use nerve_client::contracts::operations::{
    AccountsDelete, AccountsList, AccountsSave, AccountsSignIn, AccountsTest,
    AgentConfigurationGet, AgentConfigurationReload, AgentConfigurationRepairApply,
    AgentConfigurationRepairPreview, AgentConfigurationSave, AgentProfilesList, AgentProfilesRead,
    AgentProfilesReset, AgentProfilesSave, AuthProvidersList, ConfigurationDecide,
    ConfigurationReview, ConversationDefaultsGet, ConversationDefaultsSave, ExtensionsGet,
    ExtensionsReload, ExtensionsReset, ExtensionsSave, ExtensionsTrustProject,
    ExtensionsUiContributions, McpServersDisconnect, McpServersList, McpServersRemove,
    McpServersSave, McpServersTest, ModelList, PermissionConfigurationGet, PermissionRuleDelete,
    PermissionRuleSave, PermissionRuleSetList, PromptSuggestionCreate,
    PromptSuggestionEnabledUpdate, PromptSuggestionProjectFileTrust, PromptSuggestionStatusesList,
    SettingsGet, SettingsUpdate, SkillList, ToolList,
};
use nerve_client::{Client, DaemonTarget};
use serde_json::Value;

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
    /// The sign-in routes are HTTP, not protocol operations: the key secrets
    /// are encrypted with, and one flow by `flowId`.
    CredentialKey,
    FlowGet,
    FlowRespond,
    FlowCancel,
    /// The pages enabled extensions add to a project.
    ExtensionPages,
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
    /// A blocking HTTP route, off the UI thread.
    fn http(
        &self,
        call: impl FnOnce(&DaemonTarget) -> anyhow::Result<Value> + Send + 'static,
    ) -> Reply {
        let daemon = self.daemon.clone();
        let task = self
            .background
            .spawn(async move { call(&daemon).map_err(|e| e.to_string()) });
        task.boxed_local()
    }
}

fn flow_id(params: &Value) -> String {
    params["flowId"].as_str().unwrap_or_default().to_string()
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
            Method::ExtensionPages => send::<ExtensionsUiContributions>(workbench, params),
            Method::CredentialKey => self.http(|daemon| {
                let key = nerve_client::get_credential_key(daemon)?;
                Ok(serde_json::to_value(key)?)
            }),
            Method::FlowGet => {
                self.http(move |d| nerve_client::get_sign_in_flow(d, &flow_id(&params)))
            }
            Method::FlowRespond => self.http(move |d| {
                nerve_client::respond_sign_in_flow(d, &flow_id(&params), &params["response"])
            }),
            Method::FlowCancel => {
                self.http(move |d| nerve_client::cancel_sign_in_flow(d, &flow_id(&params)))
            }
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
