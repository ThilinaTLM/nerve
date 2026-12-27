use gpui::{AppContext as _, TestAppContext};
use serde_json::json;

use super::*;
use crate::settings::api::fake::{fake, hub};

#[gpui::test]
fn a_download_turns_the_feature_on_even_after_the_page_closed(cx: &mut TestAppContext) {
    let hub = hub(cx);
    let api = fake();
    api.answers.borrow_mut().push((
        Method::PacksInstall,
        json!({ "pack": { "id": "kokoro", "status": "downloading" } }),
    ));
    let store = cx.new(|cx| SettingsStore::new(hub.clone(), api.clone(), cx));
    let catalog =
        cx.new(|cx| Catalog::new(Feature::ReadAloud, &hub, api.clone(), store.clone(), cx));
    cx.run_until_parked();
    catalog.update(cx, |catalog, cx| catalog.download("kokoro", cx));
    drop(catalog);
    cx.run_until_parked();
    assert_eq!(
        api.sent(Method::SettingsUpdate),
        vec![json!({ "speech": {
            "enabled": true,
            "engine": { "kind": "local", "pack": "kokoro" },
        } })]
    );
}

#[gpui::test]
fn a_refused_action_saves_nothing_and_stays_until_dismissed(cx: &mut TestAppContext) {
    let hub = hub(cx);
    let api = fake();
    api.answers.borrow_mut().push((
        Method::PacksList,
        json!({ "packs": [{ "id": "p", "status": "installed" }] }),
    ));
    let store = cx.new(|cx| SettingsStore::new(hub.clone(), api.clone(), cx));
    let catalog =
        cx.new(|cx| Catalog::new(Feature::Dictation, &hub, api.clone(), store.clone(), cx));
    cx.run_until_parked();
    catalog.update(cx, |catalog, cx| catalog.remove("p", true, cx));
    cx.run_until_parked();
    assert!(api.sent(Method::SettingsUpdate).is_empty());
    catalog.read_with(cx, |catalog, _| {
        assert_eq!(catalog.errors["p"], "not faked");
        assert_eq!(catalog.packs.len(), 1);
    });
}

#[gpui::test]
fn the_speech_status_is_read_out_of_its_reply(cx: &mut TestAppContext) {
    let hub = hub(cx);
    let api = fake();
    api.answers.borrow_mut().push((
        Method::SpeechStatus,
        json!({ "status": { "state": "ready" } }),
    ));
    let store = cx.new(|cx| SettingsStore::new(hub.clone(), api.clone(), cx));
    let catalog = cx.new(|cx| Catalog::new(Feature::ReadAloud, &hub, api, store, cx));
    cx.run_until_parked();
    catalog.read_with(cx, |catalog, _| {
        assert_eq!(catalog.status, Some(json!({ "state": "ready" })));
    });
}
