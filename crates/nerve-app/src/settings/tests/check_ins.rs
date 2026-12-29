use gpui::TestAppContext;

use super::*;
use crate::settings::api::Method;
use crate::settings::api::fake;

/// A save sends the whole group, and a value out of range is not sent.
#[gpui::test]
fn an_edit_keeps_the_other_values(cx: &mut TestAppContext) {
    let hub = fake::hub(cx);
    let api = fake::fake();
    let store = cx.new(|cx| SettingsStore::new(hub, api.clone(), cx));
    // The first load would replace the draft.
    cx.run_until_parked();
    let saved = json!({
        "enabled": true, "commandMinutes": 20, "subagentSilentMinutes": 10,
        "subagentRunMinutes": 30,
    });
    store.update(cx, |store, cx| {
        store.replace_draft(json!({ "checkIns": saved }), cx)
    });
    let window = cx.add_empty_window();
    let page = window.update(|window, cx| cx.new(|cx| CheckInsPage::with_store(store, window, cx)));
    let mut type_minutes = |text: &str| {
        page.update(window, |page, cx| {
            page.inputs[0].update(cx, |input, cx| input.set_text(text, cx));
            page.commit(0, cx);
            page.inputs[0].read(cx).text().to_string()
        })
    };
    assert_eq!(type_minutes("0"), "20");
    assert_eq!(type_minutes("soon"), "20");
    assert_eq!(type_minutes("45"), "45");
    window.run_until_parked();
    let mut next = saved.clone();
    next["commandMinutes"] = 45.into();
    assert_eq!(
        api.sent(Method::SettingsUpdate),
        [json!({ "checkIns": next })]
    );
}
