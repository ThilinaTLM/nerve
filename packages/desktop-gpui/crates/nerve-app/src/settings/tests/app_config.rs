use gpui::TestAppContext;
use serde_json::json;

use super::*;
use crate::settings::api::fake;

const ALLOW: Key = ("network", "allowRemote");

fn snapshot(allow: bool, host: &str) -> Value {
    let leaf = |value: Value| {
        json!({
            "activeValue": value, "savedValue": value, "editable": true,
            "source": { "kind": "settings" }, "restartTarget": "daemon",
            "pendingRestart": false,
        })
    };
    json!({ "application": { "network": {
        "allowRemote": leaf(json!(allow)), "host": leaf(json!(host)),
    } } })
}

#[test]
fn a_fixed_setting_shows_the_active_value_and_who_fixed_it() {
    let mut value = snapshot(false, "a");
    let host = &mut value["application"]["network"]["host"];
    host["editable"] = json!(false);
    host["activeValue"] = json!("b");
    host["source"] = json!({ "kind": "environment", "name": "NERVE_HOST" });
    host["pendingRestart"] = json!(true);
    let leaf = leaf(&value, ("network", "host")).unwrap();
    assert_eq!(leaf.text(), "b");
    assert_eq!(leaf.locked.as_deref(), Some("Set by NERVE_HOST."));
    assert_eq!(pending_restarts(&value, &["network"]), (true, false));
    assert_eq!(pending_restarts(&value, &["daemon"]), (false, false));
}

#[gpui::test]
fn a_setting_changed_elsewhere_is_not_overwritten(cx: &mut TestAppContext) {
    let hub = fake::hub(cx);
    let api = fake::fake();
    api.configuration.replace(Some(snapshot(false, "a")));
    let documents = cx.new(|cx| AgentDocuments::new(hub, api.clone(), None, cx));
    let config = cx.update(|cx| AppConfig::new(&documents, cx));
    cx.run_until_parked();

    // Another client turned it on since this page read it.
    api.configuration.replace(Some(snapshot(true, "a")));
    config.update(cx, |config, cx| {
        let seen = config.seen(ALLOW);
        config.save(json!({}), vec![seen], cx);
    });
    cx.run_until_parked();
    assert!(api.sent(Method::ApplicationConfigurationUpdate).is_empty());
    config.read_with(cx, |config, _| {
        assert_eq!(config.error.as_deref(), Some(CONFLICT));
        assert!(config.leaf(ALLOW).unwrap().on());
    });

    // Seen as it now is, the save goes through.
    config.update(cx, |config, cx| {
        let seen = config.seen(ALLOW);
        config.save(json!({ "application": {} }), vec![seen], cx);
    });
    cx.run_until_parked();
    assert_eq!(api.sent(Method::ApplicationConfigurationUpdate).len(), 1);
}

#[gpui::test]
fn a_load_that_answers_late_does_not_bring_old_values_back(cx: &mut TestAppContext) {
    let hub = fake::hub(cx);
    let api = fake::fake();
    api.configuration.replace(Some(snapshot(false, "a")));
    let documents = cx.new(|cx| AgentDocuments::new(hub, api.clone(), None, cx));
    let config = cx.update(|cx| AppConfig::new(&documents, cx));
    cx.run_until_parked();

    api.hold
        .borrow_mut()
        .push(Method::ApplicationConfigurationGet);
    config.update(cx, |config, cx| config.load(cx));
    api.hold.borrow_mut().clear();
    // Saved while the load is out.
    api.configuration.replace(Some(snapshot(true, "a")));
    config.update(cx, |config, cx| {
        let seen = (ALLOW, json!(true));
        config.save(json!({ "application": {} }), vec![seen], cx);
    });
    cx.run_until_parked();
    api.reply(Ok(snapshot(false, "a")));
    cx.run_until_parked();
    config.read_with(cx, |config, _| assert!(config.leaf(ALLOW).unwrap().on()));
}
