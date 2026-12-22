//! The daemon operations Settings calls, behind a trait so tests can see
//! which scope every request names and hold replies back.

use std::rc::Rc;

use futures::future::{FutureExt as _, LocalBoxFuture};
use gpui::{App, Entity, Global};
use nerve_client::Client;
use nerve_client::contracts::Operation;
use nerve_client::contracts::operations::{
    AccountsList, AgentConfigurationGet, AgentConfigurationReload, AgentConfigurationSave,
    AgentProfilesList, AuthProvidersList, ConfigurationDecide, ConfigurationReview,
    ConversationDefaultsGet, ConversationDefaultsSave, ExtensionsGet, McpServersDisconnect,
    McpServersList, McpServersRemove, McpServersSave, McpServersTest, ModelList,
    PermissionRuleSetList, SettingsGet, SettingsUpdate, SkillList, ToolList,
};
use serde_json::Value;

use crate::hub::Hub;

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
}

pub type Reply = LocalBoxFuture<'static, Result<Value, String>>;

pub trait SettingsApi {
    fn call(&self, method: Method, params: Value) -> Reply;
}

struct DaemonApi {
    conversations: Client,
    workbench: Client,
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
    })
}

#[cfg(test)]
#[path = "tests/fake_api.rs"]
pub mod fake;
