use std::cell::RefCell;

use futures::FutureExt as _;
use gpui::TestAppContext;
use serde_json::json;

use super::*;
use crate::settings::api::{Method, Reply, SettingsApi, fake::hub};

#[derive(Default)]
struct Daemon {
    saves: RefCell<Vec<Value>>,
}

impl SettingsApi for Daemon {
    fn call(&self, method: Method, params: Value) -> Reply {
        let reply = match method {
            Method::McpSave => {
                self.saves.borrow_mut().push(params);
                Ok(json!({ "status": "invalid", "problems": ["No."] }))
            }
            _ => Ok(json!({
                "servers": [], "file": { "path": "/p/mcp.json", "exists": false, "problems": [] },
            })),
        };
        async move { reply }.boxed_local()
    }
}

#[gpui::test]
fn pasted_json_fills_the_form_and_a_secret_is_masked_and_sent_apart(cx: &mut TestAppContext) {
    let hub = hub(cx);
    let daemon = Rc::new(Daemon::default());
    let api = daemon.clone();
    let servers = cx.update(|cx| cx.new(|cx| McpServers::new(hub, api, None, cx)));
    let (dialog, cx) = cx.add_window_view(|window, cx| {
        AddServerDialog::new(servers, Rc::new(|_, _, _, _| {}), window, cx)
    });
    dialog.update_in(cx, |dialog, window, cx| {
        dialog.json_mode = true;
        dialog.json.update(cx, |json, cx| {
            json.load_document(
                r#"{"mcpServers":{"a":{"command":"a","env":{"TOKEN":"t0p"}},"b":{"command":"b"}}}"#,
                cx,
            )
        });
        dialog.show_form(window, cx);
        assert!(!dialog.json_mode);
        assert_eq!(
            dialog.notice.as_deref(),
            Some("Found 2 servers; filled in a. Add the others one by one.")
        );
        // Marked secret: the field is masked and the value goes to the vault.
        let env = dialog.fields.read(cx).env.clone();
        let mut rows = env.read(cx).values(cx);
        rows[0].secret = true;
        env.update(cx, |env, cx| env.set(&rows, window, cx));
        dialog.save(false, window, cx);
    });
    cx.run_until_parked();
    let saves = daemon.saves.borrow();
    assert_eq!(saves[0]["entry"]["env"]["TOKEN"], "${secret:a_TOKEN}");
    assert_eq!(saves[0]["secrets"], json!({ "a_TOKEN": "t0p" }));
    assert_eq!(saves[0]["target"], json!({ "scope": "user" }));
    dialog.read_with(cx, |dialog, _| {
        assert_eq!(dialog.error.as_deref(), Some("No."))
    });
}
