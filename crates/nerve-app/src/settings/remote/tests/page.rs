use gpui::TestAppContext;
use serde_json::json;

use super::*;
use crate::settings::api::fake;

fn leaf(value: Value) -> Value {
    json!({
        "activeValue": value, "savedValue": value, "editable": true,
        "source": { "kind": "settings" }, "restartTarget": "daemon",
        "pendingRestart": false,
    })
}

/// Exposure is never switched on by saving something else, and each save
/// names only what it changes.
#[gpui::test]
fn each_network_save_sends_only_its_own_setting(cx: &mut TestAppContext) {
    let hub = fake::hub(cx);
    let api = fake::fake();
    api.configuration
        .replace(Some(json!({ "application": { "network": {
        "allowRemote": leaf(json!(false)), "mobileHttps": leaf(json!(false)),
        "httpsPort": leaf(json!(3748)), "remoteEnabled": leaf(json!(false)),
        "remoteMethod": leaf(json!("lan")), "tailscalePort": leaf(json!(443)),
    } } })));
    let documents = cx.new(|cx| AgentDocuments::new(hub, api.clone(), None, cx));
    let window = cx.add_empty_window();
    let page = window.update(|window, cx| {
        cx.new(|cx| RemoteAccessPage::new(PageContext { documents }, window, cx))
    });
    window.run_until_parked();

    page.update_in(window, |page, window, cx| {
        page.https_port.sync(&page.config, window, cx);
        page.https_port
            .input
            .update(cx, |input, cx| input.set_text("8443", cx));
        page.commit_port(cx);
    });
    window.run_until_parked();
    page.update_in(window, |page, window, cx| {
        page.change_access("Change", window, cx, |page, cx| page.set_method("iroh", cx));
    });
    window.run_until_parked();
    page.update(window, |page, cx| page.set_enabled(true, cx));
    window.run_until_parked();

    let remote = |change| json!({ "application": { "network": { "remoteAccess": change } } });
    assert_eq!(
        api.sent(Method::ApplicationConfigurationUpdate),
        [
            json!({ "application": { "network": { "httpsPort": 8443 } } }),
            remote(json!({ "method": "iroh" })),
            remote(json!({ "enabled": true })),
        ]
    );
}

/// Also while the field keeps the focus, and Enter then saves it again.
#[gpui::test]
fn a_port_that_conflicts_gives_way_to_the_saved_one(cx: &mut TestAppContext) {
    let hub = fake::hub(cx);
    let api = fake::fake();
    let configuration =
        |port: u16| json!({ "application": { "network": { "httpsPort": leaf(json!(port)) } } });
    api.configuration.replace(Some(configuration(3748)));
    let documents = cx.new(|cx| AgentDocuments::new(hub, api.clone(), None, cx));
    let window = cx.add_empty_window();
    let page = window.update(|window, cx| {
        cx.new(|cx| RemoteAccessPage::new(PageContext { documents }, window, cx))
    });
    window.run_until_parked();

    let type_port = |page: &mut RemoteAccessPage, cx: &mut Context<RemoteAccessPage>| {
        page.https_port
            .input
            .update(cx, |input, cx| input.set_text("8443", cx));
        page.commit_port(cx);
    };
    page.update_in(window, |page, window, cx| {
        page.https_port.sync(&page.config, window, cx);
        window.focus(&page.https_port.input.focus_handle(cx), cx);
    });
    // Changed elsewhere after the field was filled.
    api.configuration.replace(Some(configuration(9000)));
    page.update(window, type_port);
    window.run_until_parked();
    assert!(api.sent(Method::ApplicationConfigurationUpdate).is_empty());
    page.read_with(window, |page, cx| {
        assert_eq!(page.https_port.input.read(cx).text(), "9000");
    });

    page.update(window, type_port);
    window.run_until_parked();
    assert_eq!(api.sent(Method::ApplicationConfigurationUpdate).len(), 1);
}

/// A used code must not stay on screen, and other pages make none.
#[gpui::test]
fn a_code_is_made_once_and_again_after_a_device_paired(cx: &mut TestAppContext) {
    let hub = fake::hub(cx);
    let api = fake::fake();
    api.configuration
        .replace(Some(json!({ "application": { "network": {
        "remoteEnabled": leaf(json!(true)), "remoteMethod": leaf(json!("iroh")),
    } } })));
    api.answers
        .borrow_mut()
        .push((Method::Status, json!({
        "origin": "http://127.0.0.1:1",
        "remoteAccess": { "method": "iroh", "status": { "state": "ready", "address": "iroh://a" } },
    })));
    let documents = cx.new(|cx| AgentDocuments::new(hub.clone(), api.clone(), None, cx));
    let window = cx.add_empty_window();
    let page = window.update(|window, cx| {
        cx.new(|cx| RemoteAccessPage::new(PageContext { documents }, window, cx))
    });
    let codes = || {
        let calls = api.sent(Method::Access);
        let made = calls.iter().filter(|c| c["path"] == "/pairing-codes");
        made.count()
    };
    let show = |item: Option<&'static str>, window: &mut gpui::VisualTestContext| {
        window.run_until_parked();
        page.update_in(window, |page, window, cx| {
            page.blocks(item, PageLayout { narrow: false }, window, cx);
        });
        window.run_until_parked();
    };
    show(Some("devices"), window);
    assert_eq!(codes(), 0);
    show(None, window);
    show(None, window);
    assert_eq!(codes(), 1);
    hub.update(window, |_, cx| {
        cx.emit(HubEvent::WorkbenchNotice {
            event_type: "access.device_paired".into(),
            data: json!({}),
        })
    });
    show(None, window);
    assert_eq!(codes(), 2);
}
