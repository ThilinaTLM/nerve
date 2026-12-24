//! A daemon stand-in that records every request and answers when told to.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use futures::FutureExt as _;
use futures::channel::{mpsc::unbounded, oneshot};
use gpui::{AppContext as _, Entity, TestAppContext};
use nerve_client::{Client, DaemonTarget};
use nerve_ui::{Theme, ThemeId};
use serde_json::{Value, json};

use super::{Method, Reply, SettingsApi};
use crate::hub::Hub;

#[derive(Default)]
pub struct FakeApi {
    pub calls: RefCell<Vec<(Method, Value)>>,
    /// Saves whose reply the test still holds.
    pub held: RefCell<Vec<oneshot::Sender<Result<Value, String>>>>,
    /// What `applicationConfiguration.get` and `update` answer.
    pub configuration: RefCell<Option<Value>>,
    /// Methods whose reply the test holds, like a save's.
    pub hold: RefCell<Vec<Method>>,
    /// Fixed answers of other methods.
    pub answers: RefCell<Vec<(Method, Value)>>,
    /// What `configuration.review` answers.
    pub review: RefCell<Option<Value>>,
}

impl FakeApi {
    /// The params of every call of `method`, in order.
    pub fn sent(&self, method: Method) -> Vec<Value> {
        self.calls
            .borrow()
            .iter()
            .filter(|(m, _)| *m == method)
            .map(|(_, params)| params.clone())
            .collect()
    }

    pub fn reply(&self, result: Result<Value, String>) {
        let sender = self.held.borrow_mut().remove(0);
        sender.send(result).expect("the save is waited for");
    }
}

impl SettingsApi for FakeApi {
    fn call(&self, method: Method, params: Value) -> Reply {
        self.calls.borrow_mut().push((method, params.clone()));
        if matches!(
            method,
            Method::AgentSave | Method::DefaultsSave | Method::SettingsUpdate | Method::Decide
        ) || self.hold.borrow().contains(&method)
        {
            let (sender, reply) = oneshot::channel();
            self.held.borrow_mut().push(sender);
            return async move { reply.await.unwrap_or_else(|e| Err(e.to_string())) }.boxed_local();
        }
        if let Some((_, value)) = self.answers.borrow().iter().find(|(m, _)| *m == method) {
            let value = value.clone();
            return async move { Ok(value) }.boxed_local();
        }
        let project = params["scope"]["scope"] == "project";
        let reply = match method {
            // The digest names the scope, so a test sees whose was sent.
            Method::AgentGet => Ok(json!({
                "status": "available",
                "source": { "revision": 1, "digest": if project { "project" } else { "user" } },
                "overrides": {},
                "inherited": {},
            })),
            Method::SettingsGet => Ok(json!({ "ui": { "a": 1 } })),
            Method::ApplicationConfigurationGet | Method::ApplicationConfigurationUpdate => self
                .configuration
                .borrow()
                .clone()
                .ok_or_else(|| "not faked".to_string()),
            Method::Access => Ok(json!({})),
            // The user's `agent.json` is trusted unless a test says otherwise.
            Method::Review => self
                .review
                .borrow()
                .clone()
                // A review faked for another item says nothing about this one.
                .filter(|review| review["target"]["id"] == params["id"])
                .or_else(|| (params["id"] == "agent.json").then(|| trusted_review(&params)))
                .ok_or_else(|| "not faked".to_string()),
            _ => Err("not faked".to_string()),
        };
        async move { reply }.boxed_local()
    }
}

fn trusted_review(target: &Value) -> Value {
    json!({
        "target": target, "name": "agent.json", "kindLabel": "Agent settings",
        "state": "trusted", "changedSinceDecision": false,
        "items": [], "sources": [], "digest": "user",
    })
}

/// A hub without a daemon, holding the projects `proj_a` and `proj_b`.
pub fn hub(cx: &mut TestAppContext) -> Entity<Hub> {
    let home: PathBuf = std::env::temp_dir().join("nerve-gpui-no-daemon");
    let (_, conversations) = unbounded();
    let (_, workbench) = unbounded();
    let hub = cx.update(|cx| {
        cx.set_global(Theme::new(ThemeId::NerveDark));
        cx.new(|cx| {
            Hub::with_channels(
                DaemonTarget::new(home),
                None,
                (Client::offline(), conversations),
                (Client::offline(), workbench),
                cx,
            )
        })
    });
    let projects = ["proj_a", "proj_b"]
        .map(|id| {
            serde_json::from_value(json!({
                "id": id, "name": id, "directory": format!("/tmp/{id}"),
                "createdAt": "2026-01-01T00:00:00.000Z",
                "updatedAt": "2026-01-01T00:00:00.000Z",
            }))
            .expect("a project")
        })
        .to_vec();
    let index = hub.read_with(cx, |hub, _| hub.index.clone());
    index.update(cx, |index, cx| index.set_projects(projects, cx));
    hub
}

pub fn fake() -> Rc<FakeApi> {
    Rc::new(FakeApi::default())
}
