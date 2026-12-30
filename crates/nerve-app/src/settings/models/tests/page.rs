use std::rc::Rc;

use gpui::TestAppContext;

use super::*;
use crate::settings::api::fake::{fake, hub};

/// A place that cannot be saved is named, and does not stop the others.
#[gpui::test]
fn a_failed_place_does_not_stop_the_rest(cx: &mut TestAppContext) {
    let api = fake();
    let old = json!({ "provider": "p", "modelId": "old" });
    let defaults = json!({
        "status": "available", "source": { "revision": 3, "digest": "d" },
        "effective": { "scopedModels": [old] },
    });
    let profile = json!({
        "name": "dev", "source": "user", "trustState": "trusted",
        "definition": {
            "name": "dev", "label": "Dev", "usableBy": "subagent",
            "recommendations": { "model": old },
        },
    });
    // `agentProfiles.save` is not faked, so it fails.
    *api.answers.borrow_mut() = vec![
        (Method::DefaultsGet, defaults),
        (
            Method::ProfilesRead,
            json!({ "status": "available", "profile": profile, "localDigest": "x" }),
        ),
        (Method::ProfilesList, json!({ "profiles": [profile] })),
        (Method::ModelList, json!({ "models": [] })),
        (Method::ProvidersList, json!({ "providers": [] })),
    ];
    let hub = hub(cx);
    let documents = cx.new(|cx| AgentDocuments::new(hub, Rc::clone(&api) as _, None, cx));
    let cx = cx.add_empty_window();
    let page =
        cx.update(|window, cx| cx.new(|cx| ModelsPage::new(PageContext { documents }, window, cx)));
    cx.run_until_parked();
    let model = |id: &str| ModelRef {
        provider: "p".into(),
        model_id: id.into(),
    };
    page.update(cx, |page, cx| {
        page.replace(model("old"), model("new"), &["dev".into()], true, cx)
    });
    cx.run_until_parked();
    let sent = api.sent(Method::DefaultsSave);
    assert_eq!(
        sent[0]["changes"]["scopedModels"],
        json!([model("new").to_json()])
    );
    api.reply(Ok(json!({ "status": "saved" })));
    cx.run_until_parked();
    page.read_with(cx, |page, _| {
        assert_eq!(page.failed, ["Dev: not faked"]);
        assert_eq!(page.done, None);
    });
}
