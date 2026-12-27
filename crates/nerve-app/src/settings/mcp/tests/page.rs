use std::cell::RefCell;

use futures::FutureExt as _;
use gpui::TestAppContext;
use serde_json::{Value, json};

use super::*;
use crate::settings::api::{Method, Reply, SettingsApi, fake::hub};

#[derive(Default)]
struct Daemon {
    /// The listed server's review state.
    review: &'static str,
    calls: RefCell<Vec<(Method, Value)>>,
}

impl Daemon {
    fn count(&self, method: Method) -> usize {
        self.calls
            .borrow()
            .iter()
            .filter(|(m, _)| *m == method)
            .count()
    }
}

impl SettingsApi for Daemon {
    fn call(&self, method: Method, params: Value) -> Reply {
        self.calls.borrow_mut().push((method, params));
        let reply = match method {
            Method::McpList => Ok(json!({
                "servers": [{
                    "name": "a", "scope": "user", "inherited": false, "replacesUser": false,
                    "shadowed": false, "entry": { "command": "x" },
                    "state": if self.review == "trusted" { "idle" } else { "needs_review" },
                    "review": self.review, "enabled": true, "secrets": [],
                }],
                "file": { "path": "/p/mcp.json", "exists": true, "problems": [] },
            })),
            Method::McpTest => Ok(json!({ "status": "ok", "tools": [], "resources": [] })),
            Method::McpRemove => Ok(json!({ "removed": true })),
            Method::AgentGet => Ok(json!({
                "status": "available", "source": { "revision": 1, "digest": "d" },
                "overrides": {}, "inherited": {},
            })),
            _ => Err("not faked".to_string()),
        };
        async move { reply }.boxed_local()
    }
}

struct Shown(Entity<McpPage>);

impl gpui::Render for Shown {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let blocks = self.0.update(cx, |page, cx| {
            page.blocks(Some("user:a"), PageLayout::default(), window, cx)
        });
        v_flex().children(blocks.into_iter().map(|(_, block)| block))
    }
}

fn open<'a>(
    review: &'static str,
    cx: &'a mut TestAppContext,
) -> (Entity<McpPage>, Rc<Daemon>, &'a mut gpui::VisualTestContext) {
    let hub = hub(cx);
    let daemon = Rc::new(Daemon {
        review,
        ..Daemon::default()
    });
    let api = daemon.clone();
    let documents = cx.update(|cx| cx.new(|cx| AgentDocuments::new(hub, api, None, cx)));
    let (shown, cx) = cx.add_window_view(|window, cx| {
        let ctx = PageContext { documents };
        Shown(cx.new(|cx| McpPage::new(ctx, window, cx)))
    });
    cx.run_until_parked();
    shown.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    let page = shown.read_with(cx, |shown, _| shown.0.clone());
    (page, daemon, cx)
}

#[gpui::test]
fn a_trusted_server_is_editable_and_tested_once(cx: &mut TestAppContext) {
    let (page, daemon, cx) = open("trusted", cx);
    page.read_with(cx, |page, _| {
        assert!(page.detail.as_ref().is_some_and(|d| d.editor.is_some()))
    });
    assert_eq!(daemon.count(Method::McpTest), 1);
    page.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    assert_eq!(daemon.count(Method::McpTest), 1);
    page.update(cx, |page, cx| page.remove(Scope::User, "a", cx));
    cx.run_until_parked();
    assert_eq!(daemon.count(Method::McpRemove), 1);
    assert_eq!(daemon.count(Method::McpSave), 0);
}

#[gpui::test]
fn a_waiting_server_is_neither_editable_nor_tested(cx: &mut TestAppContext) {
    let (page, daemon, cx) = open("needs_review", cx);
    page.read_with(cx, |page, _| {
        assert!(page.detail.as_ref().is_some_and(|d| d.editor.is_none()))
    });
    assert_eq!(daemon.count(Method::McpTest), 0);
    // The entry's own review (the user's agent.json has its own).
    let reviews = daemon
        .calls
        .borrow()
        .iter()
        .filter(|(m, p)| *m == Method::Review && p["kind"] == "mcp-servers")
        .count();
    assert_eq!(reviews, 1);
}
