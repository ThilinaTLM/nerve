use std::cell::RefCell;
use std::rc::Rc;

use futures::FutureExt as _;
use gpui::{AppContext as _, TestAppContext};
use serde_json::{Value, json};

use super::*;
use crate::settings::api::{Method, Reply, SettingsApi, fake::hub};

/// Both documents hold `overrides` for their scope; saves are recorded.
#[derive(Default)]
struct Daemon {
    user: Value,
    project: Value,
    saves: RefCell<Vec<Value>>,
    /// How many saves are refused first.
    refuse: std::cell::Cell<usize>,
    /// Refuses them as a conflict instead of `invalid`.
    conflict: bool,
}

impl SettingsApi for Daemon {
    fn call(&self, method: Method, params: Value) -> Reply {
        let project = params["scope"]["scope"] == "project";
        let reply = match method {
            Method::AgentGet => Ok(json!({
                "status": "available",
                // No file yet, so there is no trust to check.
                "source": { "revision": 1, "digest": "missing" },
                "overrides": if project { &self.project } else { &self.user },
                "inherited": {},
            })),
            Method::AgentSave => {
                self.saves.borrow_mut().push(params);
                let refused = self.refuse.get();
                self.refuse.set(refused.saturating_sub(1));
                let refusal = if self.conflict { "conflict" } else { "invalid" };
                Ok(json!({ "status": if refused > 0 { refusal } else { "saved" } }))
            }
            _ => Err("not faked".to_string()),
        };
        async move { reply }.boxed_local()
    }
}

fn documents(
    user: Value,
    project: Value,
    cx: &mut TestAppContext,
) -> (Entity<AgentDocuments>, Rc<Daemon>) {
    let hub = hub(cx);
    let daemon = Rc::new(Daemon {
        user,
        project,
        ..Daemon::default()
    });
    let api = daemon.clone();
    let documents =
        cx.update(|cx| cx.new(|cx| AgentDocuments::new(hub, api, Some("proj_a".into()), cx)));
    cx.run_until_parked();
    (documents, daemon)
}

fn row(name: &str, scope: &str) -> ServerRow {
    serde_json::from_value(json!({
        "name": name, "scope": scope, "inherited": false, "replacesUser": false,
        "shadowed": false, "entry": { "command": "x" }, "state": "idle",
        "review": "trusted", "enabled": true, "secrets": [],
    }))
    .expect("a row")
}

/// The scope, changes and resets of every save.
fn saved(daemon: &Daemon) -> Vec<(String, Value, Value)> {
    daemon
        .saves
        .borrow()
        .iter()
        .map(|p| {
            (
                p["scope"]["scope"].as_str().unwrap_or_default().to_string(),
                p["changes"].clone(),
                p["resets"].clone(),
            )
        })
        .collect()
}

fn choice(name: &str, on: bool) -> Value {
    json!({ "mcpServers": { "servers": { name: on } } })
}

#[gpui::test]
fn a_switch_writes_only_the_layer_that_changes(cx: &mut TestAppContext) {
    let (documents, daemon) = documents(json!({}), json!({}), cx);
    cx.update(|cx| change(&row("a", "user"), Layer::Project, false, &documents, cx).detach());
    cx.run_until_parked();
    assert_eq!(
        saved(&daemon),
        [("project".into(), choice("a", false), json!([]))]
    );
}

#[gpui::test]
fn a_project_choice_matching_the_user_again_is_removed(cx: &mut TestAppContext) {
    let (documents, daemon) = documents(json!({}), choice("a", false), cx);
    cx.update(|cx| change(&row("a", "user"), Layer::Project, true, &documents, cx).detach());
    cx.run_until_parked();
    assert_eq!(
        saved(&daemon),
        [(
            "project".into(),
            json!({}),
            json!(["/overrides/mcpServers/servers/a"])
        )]
    );
}

#[gpui::test]
fn unused_entries_are_listed_and_cleared_per_layer(cx: &mut TestAppContext) {
    let (documents, daemon) = documents(choice("gone", false), choice("old", true), cx);
    let rows = [row("a", "user")];
    let entries = cx.update(|cx| unused(&rows, &documents, cx));
    assert_eq!(
        entries
            .iter()
            .map(|e| (e.layer, e.name.as_str(), e.enabled))
            .collect::<Vec<_>>(),
        [(Layer::User, "gone", false), (Layer::Project, "old", true)]
    );
    cx.update(|cx| clear_unused(&entries, &documents, cx).detach());
    cx.run_until_parked();
    let resets: Vec<_> = saved(&daemon)
        .into_iter()
        .map(|(scope, _, resets)| (scope, resets))
        .collect();
    assert_eq!(
        resets,
        [
            (
                "user".to_string(),
                json!(["/overrides/mcpServers/servers/gone"])
            ),
            (
                "project".to_string(),
                json!(["/overrides/mcpServers/servers/old"])
            ),
        ]
    );
}

#[gpui::test]
fn a_rename_moves_each_layers_decision(cx: &mut TestAppContext) {
    let (documents, daemon) = documents(choice("a", false), choice("a", true), cx);
    cx.update(|cx| rename("a", &row("b", "user"), &documents, cx).detach());
    cx.run_until_parked();
    let reset = json!(["/overrides/mcpServers/servers/a"]);
    assert_eq!(
        saved(&daemon),
        [
            ("user".into(), choice("b", false), reset.clone()),
            ("project".into(), choice("b", true), reset),
        ]
    );
}

#[gpui::test]
fn a_rename_sends_a_refused_write_again(cx: &mut TestAppContext) {
    let (documents, daemon) = documents(choice("a", false), json!({}), cx);
    daemon.refuse.set(1);
    cx.update(|cx| rename("a", &row("b", "user"), &documents, cx).detach());
    cx.run_until_parked();
    let sent = saved(&daemon);
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0], sent[1]);
    documents.read_with(cx, |d, _| assert_eq!(d.error(Layer::User), None));
}

#[gpui::test]
fn a_rename_never_sends_a_conflicting_write_again(cx: &mut TestAppContext) {
    let hub = hub(cx);
    let daemon = Rc::new(Daemon {
        user: choice("a", false),
        project: json!({}),
        conflict: true,
        ..Daemon::default()
    });
    daemon.refuse.set(1);
    let api = daemon.clone();
    let documents =
        cx.update(|cx| cx.new(|cx| AgentDocuments::new(hub, api, Some("proj_a".into()), cx)));
    cx.run_until_parked();
    cx.update(|cx| rename("a", &row("b", "user"), &documents, cx).detach());
    cx.run_until_parked();
    assert_eq!(saved(&daemon).len(), 1);
}
