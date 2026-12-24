use std::cell::RefCell;

use futures::FutureExt as _;
use gpui::{TestAppContext, VisualTestContext};
use serde_json::{Value, json};

use super::*;
use crate::settings::api::{Method, Reply, SettingsApi, fake::hub};

fn row_json(name: &str) -> Value {
    json!({
        "name": name, "scope": "user", "inherited": false, "replacesUser": false,
        "shadowed": false, "transport": "stdio",
        "entry": { "command": "x", "env": { "TOKEN": "${secret:old_TOKEN}" } },
        "state": "idle", "review": "trusted", "enabled": true,
        "secrets": [{ "name": "old_TOKEN", "set": true }],
    })
}

#[derive(Default)]
struct Daemon {
    saves: RefCell<Vec<Value>>,
}

impl SettingsApi for Daemon {
    fn call(&self, method: Method, params: Value) -> Reply {
        let reply = match method {
            Method::McpSave => {
                let mut server = row_json(params["name"].as_str().unwrap_or_default());
                server["entry"] = params["entry"].clone();
                self.saves.borrow_mut().push(params);
                Ok(json!({ "status": "saved", "server": server }))
            }
            _ => Ok(json!({
                "servers": [], "file": { "path": "/p/mcp.json", "exists": true, "problems": [] },
            })),
        };
        async move { reply }.boxed_local()
    }
}

struct Page(Option<Entity<ServerEditor>>);

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().children(self.0.clone())
    }
}

type Renames = Rc<RefCell<Vec<(String, String)>>>;

fn open(cx: &mut TestAppContext) -> (Entity<Page>, Rc<Daemon>, Renames, &mut VisualTestContext) {
    let hub = hub(cx);
    let daemon = Rc::new(Daemon::default());
    let api = daemon.clone();
    let servers = cx.update(|cx| cx.new(|cx| McpServers::new(hub, api, None, cx)));
    let renames: Renames = Renames::default();
    let seen = renames.clone();
    let row: ServerRow = serde_json::from_value(row_json("old")).expect("a row");
    let (page, cx) = cx.add_window_view(|window, cx| {
        let on_saved: SavedEntry = Rc::new(move |from, row, _| {
            seen.borrow_mut().push((from.into(), row.name.clone()));
        });
        Page(Some(cx.new(|cx| {
            ServerEditor::new(servers, row, on_saved, window, cx)
        })))
    });
    cx.run_until_parked();
    (page, daemon, renames, cx)
}

#[gpui::test]
fn saves_only_what_changed_and_keeps_a_stored_secret(cx: &mut TestAppContext) {
    let (page, daemon, renames, cx) = open(cx);
    let editor = page.read_with(cx, |page, _| page.0.clone().expect("open"));
    editor.update_in(cx, |editor, window, cx| editor.commit(false, window, cx));
    cx.run_until_parked();
    assert!(daemon.saves.borrow().is_empty());
    editor.update_in(cx, |editor, window, cx| {
        let name = editor.fields.read(cx).name.clone();
        name.update(cx, |name, cx| name.set_text("new", cx));
        editor.commit(false, window, cx);
    });
    cx.run_until_parked();
    let saves = daemon.saves.borrow();
    assert_eq!(saves.len(), 1);
    assert_eq!(saves[0]["previousName"], "old");
    assert_eq!(saves[0]["entry"]["env"]["TOKEN"], "${secret:old_TOKEN}");
    assert_eq!(saves[0].get("secrets"), None);
    assert_eq!(*renames.borrow(), [("old".to_string(), "new".to_string())]);
}

#[gpui::test]
fn closing_the_page_saves_what_was_typed(cx: &mut TestAppContext) {
    let (page, daemon, _, cx) = open(cx);
    page.update(cx, |page, cx| {
        let editor = page.0.take().expect("open");
        let fields = editor.read(cx).fields.clone();
        let command = fields.read(cx).command.clone();
        command.update(cx, |command, cx| command.set_text("y", cx));
        cx.notify();
    });
    cx.run_until_parked();
    let saves = daemon.saves.borrow();
    assert_eq!(saves.len(), 1);
    assert_eq!(saves[0]["entry"]["command"], "y");
}
