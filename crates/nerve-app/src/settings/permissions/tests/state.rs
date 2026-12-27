use std::cell::RefCell;
use std::rc::Rc;

use futures::FutureExt as _;
use gpui::{AppContext as _, TestAppContext};
use serde_json::{Value, json};

use super::*;
use crate::settings::api::{Method, Reply, SettingsApi};

#[derive(Default)]
struct Daemon(RefCell<Vec<(Method, Value)>>);

impl SettingsApi for Daemon {
    fn call(&self, method: Method, params: Value) -> Reply {
        self.0.borrow_mut().push((method, params));
        async move { Ok(json!({ "ruleSets": [] })) }.boxed_local()
    }
}

#[gpui::test]
fn every_request_names_the_tabs_scope(cx: &mut TestAppContext) {
    let daemon = Rc::new(Daemon::default());
    let api = daemon.clone();
    let state = cx.new(|cx| Permissions::new(api, Some("proj_a".into()), cx));
    let rule = json!({ "id": "r" });
    cx.update(|cx| {
        state.update(cx, |state, cx| {
            state
                .save_rule(Origin::User, "auto", rule.clone(), None, cx)
                .detach();
            state
                .save_rule(Origin::Project, "auto", rule.clone(), Some("old"), cx)
                .detach();
            state.delete_rule(Origin::Project, "auto", "r", cx).detach();
        })
    });
    cx.run_until_parked();
    let sent = daemon.0.borrow();
    assert_eq!(
        *sent,
        [
            (Method::PermissionGet, json!({ "projectId": "proj_a" })),
            (
                Method::PermissionSave,
                json!({ "scope": "user", "ruleSetId": "auto", "rule": rule })
            ),
            (
                Method::PermissionSave,
                json!({ "scope": "project", "projectId": "proj_a", "ruleSetId": "auto",
                        "rule": rule, "previousRuleId": "old" })
            ),
            (
                Method::PermissionDelete,
                json!({ "scope": "project", "projectId": "proj_a", "ruleSetId": "auto",
                        "ruleId": "r" })
            ),
            (Method::PermissionGet, json!({ "projectId": "proj_a" })),
        ]
    );
}

/// Answers as the daemon does: without a `projectId` the project level is empty.
struct Scoped;

impl SettingsApi for Scoped {
    fn call(&self, method: Method, params: Value) -> Reply {
        let named = params.get("projectId").is_some() && method == Method::PermissionGet;
        let rules = if named {
            json!([{ "ruleSetId": "auto" }])
        } else {
            json!([])
        };
        async move { Ok(json!({ "projectOverlays": { "overlays": rules } })) }.boxed_local()
    }
}

#[gpui::test]
fn a_user_write_does_not_hide_the_projects_rules(cx: &mut TestAppContext) {
    let state = cx.new(|cx| Permissions::new(Rc::new(Scoped), Some("proj_a".into()), cx));
    cx.run_until_parked();
    cx.update(|cx| {
        state.update(cx, |state, cx| {
            state.delete_rule(Origin::User, "auto", "r", cx).detach();
        })
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let configuration = state.read(cx).configuration().unwrap();
        assert_eq!(
            configuration["projectOverlays"]["overlays"],
            json!([{ "ruleSetId": "auto" }])
        );
    });
}
