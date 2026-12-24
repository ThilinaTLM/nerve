use std::cell::RefCell;

use futures::FutureExt as _;
use gpui::{AppContext as _, TestAppContext};

use super::*;
use crate::settings::api::{Reply, fake::hub};
use crate::settings::mcp::form::{FormValues, KeyValue, entry_from_form};

#[derive(Default)]
struct Daemon {
    calls: RefCell<Vec<(Method, Value)>>,
}

impl Daemon {
    fn sent(&self, method: Method) -> Vec<Value> {
        self.calls
            .borrow()
            .iter()
            .filter(|(m, _)| *m == method)
            .map(|(_, params)| params.clone())
            .collect()
    }
}

impl SettingsApi for Daemon {
    fn call(&self, method: Method, params: Value) -> Reply {
        self.calls.borrow_mut().push((method, params));
        let reply = match method {
            Method::McpList => Ok(json!({
                "servers": [], "file": { "path": "/p/mcp.json", "exists": false, "problems": [] },
            })),
            Method::McpSave => Ok(json!({ "status": "file_invalid", "problems": ["bad"] })),
            _ => Ok(json!({ "removed": true })),
        };
        async move { reply }.boxed_local()
    }
}

fn servers(project: Option<&str>, cx: &mut TestAppContext) -> (Entity<McpServers>, Rc<Daemon>) {
    let hub = hub(cx);
    let daemon = Rc::new(Daemon::default());
    let api = daemon.clone();
    let project = project.map(str::to_string);
    let state = cx.update(|cx| cx.new(|cx| McpServers::new(hub, api, project, cx)));
    cx.run_until_parked();
    (state, daemon)
}

#[gpui::test]
fn every_operation_names_the_servers_own_scope(cx: &mut TestAppContext) {
    let (state, daemon) = servers(Some("proj_a"), cx);
    let project = json!({ "scope": "project", "projectId": "proj_a" });
    assert_eq!(daemon.sent(Method::McpList)[0]["target"], project);
    state.update(cx, |state, cx| {
        state.remove(Scope::User, "a", cx).detach();
        state.remove(Scope::Project, "a", cx).detach();
    });
    cx.run_until_parked();
    let removed = daemon.sent(Method::McpRemove);
    assert_eq!(removed[0]["target"], json!({ "scope": "user" }));
    assert_eq!(removed[1]["target"], project);
    // Each operation reads the list again.
    assert!(daemon.sent(Method::McpList).len() > 1);
}

#[gpui::test]
fn a_save_sends_secrets_apart_from_the_entry(cx: &mut TestAppContext) {
    let (state, daemon) = servers(None, cx);
    let submission = entry_from_form(&FormValues {
        name: "new".into(),
        command: "x".into(),
        env: vec![KeyValue {
            key: "TOKEN".into(),
            value: "hunter2".into(),
            secret: true,
            ..KeyValue::default()
        }],
        ..FormValues::default()
    });
    let task = state.update(cx, |state, cx| {
        state.save(Scope::User, submission, Some("old".into()), true, cx)
    });
    cx.run_until_parked();
    let outcome = futures::executor::block_on(task);
    assert_eq!(
        outcome,
        Ok(SaveOutcome::FileInvalid {
            problems: vec!["bad".into()]
        })
    );
    let sent = &daemon.sent(Method::McpSave)[0];
    assert_eq!(sent["entry"]["env"]["TOKEN"], "${secret:new_TOKEN}");
    assert_eq!(sent["secrets"], json!({ "new_TOKEN": "hunter2" }));
    assert_eq!(sent["previousName"], "old");
    assert_eq!(sent["replaceInvalid"], true);
    assert!(!sent["entry"].to_string().contains("hunter2"));
}

#[gpui::test]
fn reads_again_for_its_own_scopes_only(cx: &mut TestAppContext) {
    let (state, daemon) = servers(Some("proj_a"), cx);
    let hub = state.read_with(cx, |state, _| state.hub.clone());
    let mut reads = daemon.sent(Method::McpList).len();
    for (event_type, data, again) in [
        ("mcp.changed", json!({ "scope": { "scope": "user" } }), true),
        (
            "mcp.changed",
            json!({ "scope": { "scope": "project", "projectId": "proj_a" } }),
            true,
        ),
        (
            "mcp.changed",
            json!({ "scope": { "scope": "project", "projectId": "proj_b" } }),
            false,
        ),
        ("configuration.decided", json!({}), true),
        ("completion.changed", json!({}), false),
    ] {
        hub.update(cx, |_, cx| {
            cx.emit(HubEvent::WorkbenchNotice {
                event_type: event_type.into(),
                data,
            })
        });
        cx.run_until_parked();
        let now = daemon.sent(Method::McpList).len();
        assert_eq!(now > reads, again, "{event_type}");
        reads = now;
    }
}
