use gpui::AppContext as _;
use serde_json::json;

use gpui::Entity;

use super::*;
use crate::hub::Hub;
use crate::settings::api::fake::{FakeApi, fake, hub};
use crate::settings::documents::{AgentDocuments, CONFLICT_MESSAGE};

fn general(
    hub: &gpui::Entity<Hub>,
    api: &std::rc::Rc<FakeApi>,
    cx: &mut gpui::TestAppContext,
) -> Entity<GeneralState> {
    let documents =
        cx.new(|cx| AgentDocuments::new(hub.clone(), api.clone(), Some("proj_a".into()), cx));
    cx.new(|cx| GeneralState::new(documents, cx))
}

fn write(layer: Layer) -> Write {
    Write {
        layer,
        preference: false,
        changes: json!({ "cacheWarming": { "enabled": false } }),
        resets: Vec::new(),
    }
}

/// A tab of one project keeps writing that project while another is selected,
/// including the writes still queued behind a pending one.
#[gpui::test]
fn a_save_routes_by_the_tabs_project_across_a_project_switch(cx: &mut gpui::TestAppContext) {
    let hub = hub(cx);
    hub.update(cx, |hub, cx| hub.select_project("proj_a".into(), cx));
    let api = fake();
    let state = general(&hub, &api, cx);
    cx.run_until_parked();
    state.update(cx, |state, cx| {
        state.save(vec![write(Layer::User), write(Layer::Project)], cx)
    });
    cx.run_until_parked();
    assert_eq!(api.sent(Method::AgentSave).len(), 1);

    hub.update(cx, |hub, cx| hub.select_project("proj_b".into(), cx));
    api.reply(Ok(json!({ "status": "saved" })));
    cx.run_until_parked();

    let saves = api.sent(Method::AgentSave);
    assert_eq!(saves[0]["scope"], json!({ "scope": "user" }));
    assert_eq!(saves[0]["expectedDigest"], "user");
    assert_eq!(
        saves[1]["scope"],
        json!({ "scope": "project", "projectId": "proj_a" })
    );
    assert_eq!(saves[1]["expectedDigest"], "project");
    assert_eq!(saves[1]["expectedRevision"], 1);
}

#[gpui::test]
fn a_conflict_reloads_says_so_and_stops_the_later_writes(cx: &mut gpui::TestAppContext) {
    let hub = hub(cx);
    let api = fake();
    let state = general(&hub, &api, cx);
    cx.run_until_parked();
    let reads = api.sent(Method::AgentGet).len();
    state.update(cx, |state, cx| {
        state.save(vec![write(Layer::User), write(Layer::Project)], cx)
    });
    cx.run_until_parked();
    api.reply(Ok(json!({ "status": "conflict" })));
    cx.run_until_parked();
    assert_eq!(api.sent(Method::AgentSave).len(), 1);
    assert_eq!(api.sent(Method::AgentGet).len(), reads + 1);
    state.read_with(cx, |state, cx| {
        assert_eq!(state.error(cx), Some(CONFLICT_MESSAGE));
        assert!(!state.saving(Layer::User, false, cx) && !state.saving(Layer::Project, false, cx));
    });
}
