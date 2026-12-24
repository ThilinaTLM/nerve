use serde_json::json;

use super::*;
use crate::settings::api::fake::{FakeApi, fake, hub};

fn store(cx: &mut gpui::TestAppContext) -> (Entity<SettingsStore>, Rc<FakeApi>) {
    let hub = hub(cx);
    let api = fake();
    let store = cx.new(|cx| SettingsStore::new(hub, api.clone(), cx));
    cx.run_until_parked();
    (store, api)
}

#[gpui::test]
fn edits_are_sent_once_after_a_pause(cx: &mut gpui::TestAppContext) {
    let (store, api) = store(cx);
    store.update(cx, |store, cx| {
        store.update(json!({ "ui": { "a": 2 } }), false, cx);
        store.update(json!({ "ui": { "b": 3 } }), false, cx);
    });
    cx.run_until_parked();
    assert!(api.sent(Method::SettingsUpdate).is_empty());
    cx.executor().advance_clock(DEBOUNCE);
    cx.run_until_parked();
    assert_eq!(
        api.sent(Method::SettingsUpdate),
        vec![json!({ "ui": { "a": 2, "b": 3 } })]
    );
    api.reply(Ok(json!({ "settings": { "ui": { "a": 2, "b": 3 } } })));
    cx.run_until_parked();
    store.read_with(cx, |store, _| {
        assert_eq!(store.status, SaveStatus::Saved);
        assert_eq!(store.notice(), None);
    });
}

#[gpui::test]
fn a_failed_patch_is_kept_and_outside_changes_wait_for_it(cx: &mut gpui::TestAppContext) {
    let (store, api) = store(cx);
    store.update(cx, |store, cx| {
        store.update(json!({ "ui": { "a": 2 } }), true, cx);
    });
    cx.run_until_parked();
    api.reply(Err("disk full".into()));
    cx.run_until_parked();
    store.update(cx, |store, cx| {
        assert_eq!(store.status, SaveStatus::Error);
        assert_eq!(
            store.notice(),
            Some((Tone::Destructive, "disk full".to_string()))
        );
        store.updated(json!({ "ui": { "a": 9 } }), cx);
        assert_eq!(store.draft(), Some(&json!({ "ui": { "a": 2 } })));
        store.update(json!({ "ui": { "b": 3 } }), true, cx);
    });
    cx.run_until_parked();
    assert_eq!(
        api.sent(Method::SettingsUpdate)[1],
        json!({ "ui": { "a": 2, "b": 3 } })
    );
}
