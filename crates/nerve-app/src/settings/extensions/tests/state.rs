use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use futures::FutureExt as _;
use gpui::{AppContext as _, Entity, TestAppContext};
use serde_json::{Value, json};

use super::*;
use crate::settings::api::{Method, Reply, SettingsApi};

#[derive(Default)]
struct Daemon {
    calls: RefCell<Vec<(Method, Value)>>,
    /// What the next saves answer, instead of saving.
    refuse: RefCell<Option<Value>>,
}

impl Daemon {
    fn view(scope: &str) -> Value {
        json!({
            "file": { "status": "present", "revision": 3, "digest": scope },
            "extensions": [{
                "metadata": { "id": "acme" },
                "stored": { "settings": { "kept": "x", "unknown": { "a": 1 } } },
            }],
        })
    }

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
        self.calls.borrow_mut().push((method, params.clone()));
        let scope = params["target"]["scope"]
            .as_str()
            .unwrap_or("user")
            .to_string();
        let reply = match method {
            Method::ExtensionsGet => Self::view(&scope),
            Method::ExtensionsSave | Method::ExtensionsReset => self
                .refuse
                .borrow()
                .clone()
                .unwrap_or_else(|| json!({ "status": "saved", "view": Self::view(&scope) })),
            Method::CredentialKey => json!({
                "keyId": "k",
                "algorithm": "RSA-OAEP-256+A256GCM",
                "publicKey": TEST_KEY,
            }),
            Method::AccountsList => json!({ "accounts": [], "kinds": [] }),
            Method::AccountsSave => json!({ "account": { "id": "a1" } }),
            _ => json!({}),
        };
        async move { Ok(reply) }.boxed_local()
    }
}

/// A throwaway RSA public key; nothing is ever decrypted.
const TEST_KEY: &str = "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAl3YLve9JIXUqwZDmPUp2KLBpIkgb5KdpHFUGdKUtGy9vVOE7glXZIyxUywWBxfXseXHNRJwmnWg5P1Qxn7lIGs5NCqVSBJlNDgumo0oH3B9D1WgiTvBlg0PP00P57gVsHIQSPAgbgTlhr9BK0PI+3tU8pyEHxHfuQ80PjIgl1vg+aCpdScV8h0yJJ4tv1qlAU9KRrRZnO80CwO/KYIAGTLVFvCVwUX4BlGgAu1DBfxvBcTpPCsMklu2diqzHYxejbGCIJBvunqJRFuDnaNZe9TM3gufSz9XN7gRPjhnP9mSHP4FEQbQsexoTiGOH5FE+RPT2/EprmBPDr1hi3avQ4wIDAQAB";

fn open(cx: &mut TestAppContext, daemon: &Rc<Daemon>) -> Entity<Extensions> {
    let api = daemon.clone();
    let state = cx.new(|cx| Extensions::new(api, Some("proj_a".into()), cx));
    cx.run_until_parked();
    state
}

#[gpui::test]
fn each_level_writes_its_own_scope_against_its_own_file(cx: &mut TestAppContext) {
    let daemon = Rc::new(Daemon::default());
    let state = open(cx, &daemon);
    let on = Change::Setting("flag".into(), Some(json!(true)));
    cx.update(|cx| {
        state.update(cx, |state, cx| {
            let changes = vec![(Level::User, on), (Level::Project, Change::Enabled(None))];
            state.apply("acme".into(), changes, cx);
        })
    });
    cx.run_until_parked();
    assert_eq!(
        daemon.sent(Method::ExtensionsSave),
        [json!({
            "target": { "scope": "user" },
            "expected": { "revision": 3, "digest": "user" },
            "id": "acme",
            // Stored keys this client does not know go back unchanged.
            "entry": { "settings": { "kept": "x", "unknown": { "a": 1 }, "flag": true } },
        })]
    );
    assert_eq!(
        daemon.sent(Method::ExtensionsReset),
        [json!({
            "target": { "scope": "project", "projectId": "proj_a" },
            "expected": { "revision": 3, "digest": "project" },
            "id": "acme",
            "fields": ["enabled"],
        })]
    );
}

#[gpui::test]
fn a_conflict_reads_again_keeps_saying_why_and_sends_nothing_again(cx: &mut TestAppContext) {
    let daemon = Rc::new(Daemon::default());
    let state = open(cx, &daemon);
    *daemon.refuse.borrow_mut() = Some(json!({ "status": "conflict" }));
    let reads = daemon.sent(Method::ExtensionsGet).len();
    cx.update(|cx| {
        state.update(cx, |state, cx| {
            let changes = vec![
                (Level::User, Change::Enabled(Some(true))),
                (Level::Project, Change::Enabled(Some(true))),
            ];
            state.apply("acme".into(), changes, cx);
        })
    });
    cx.run_until_parked();
    assert_eq!(daemon.sent(Method::ExtensionsSave).len(), 1);
    assert!(daemon.sent(Method::ExtensionsGet).len() > reads);
    cx.read(|cx| {
        let state = state.read(cx);
        assert!(
            state
                .error()
                .is_some_and(|e| e.contains("changed elsewhere"))
        );
        assert!(!state.saving());
    });
}

#[gpui::test]
fn a_secret_leaves_only_as_an_encrypted_envelope(cx: &mut TestAppContext) {
    let daemon = Rc::new(Daemon::default());
    let state = open(cx, &daemon);
    let secrets = BTreeMap::from([("token".to_string(), "hunter2-secret".to_string())]);
    let saved = cx.update(|cx| {
        state.update(cx, |state, cx| {
            state.save_account(json!({ "kind": "acme" }), secrets, cx)
        })
    });
    cx.run_until_parked();
    drop(saved);
    let sent = daemon.sent(Method::AccountsSave);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["secrets"]["token"]["keyId"], "k");
    let all = format!("{:?}", daemon.calls.borrow());
    assert!(!all.contains("hunter2-secret"));
}
