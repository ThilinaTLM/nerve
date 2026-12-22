use gpui::AppContext as _;
use serde_json::json;

use super::*;
use crate::settings::api::fake::{fake, hub};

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
    let state = cx.new(|cx| GeneralState::new(hub.clone(), api.clone(), Some("proj_a".into()), cx));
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
    let state = cx.new(|cx| GeneralState::new(hub, api.clone(), Some("proj_a".into()), cx));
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
    state.read_with(cx, |state, _| {
        assert_eq!(state.error(), Some(CONFLICT_MESSAGE));
        assert!(!state.saving(Layer::User, false) && !state.saving(Layer::Project, false));
    });
}

fn reviewed(state: &str, digest: &str) -> serde_json::Value {
    json!({ "state": state, "digest": digest, "changedSinceDecision": true })
}

#[test]
fn the_users_file_is_shown_while_waiting_or_declined() {
    use TrustState::{Declined, NeedsReview, Trusted};
    assert_eq!(user_file_trust(true, None), Some(NeedsReview));
    assert_eq!(user_file_trust(false, None), None);
    assert_eq!(user_file_trust(false, Some(NeedsReview)), Some(NeedsReview));
    // The review is newer than a bell that has not read the decision yet.
    assert_eq!(user_file_trust(true, Some(Declined)), Some(Declined));
    assert_eq!(user_file_trust(true, Some(Trusted)), None);
}

#[gpui::test]
fn the_users_file_is_reviewed_and_locks_nothing(cx: &mut gpui::TestAppContext) {
    let hub = hub(cx);
    let api = fake();
    *api.review.borrow_mut() = Some(reviewed("needs_review", "one"));
    // A window without a project.
    let state = cx.new(|cx| GeneralState::new(hub.clone(), api.clone(), None, cx));
    cx.run_until_parked();
    state.read_with(cx, |state, _| {
        assert_eq!(state.user_trust(), Some(TrustState::NeedsReview));
        assert!(state.review(Layer::User).changed_since_decision);
        assert!(state.page().is_none_or(|(page, _)| page.project.is_none()));
    });
    assert_eq!(api.sent(Method::Review)[0]["scope"], "user");

    // A decision made in the review dialog.
    *api.review.borrow_mut() = Some(reviewed("trusted", "one"));
    hub.update(cx, |_, cx| {
        cx.emit(HubEvent::WorkbenchNotice {
            event_type: "configuration.decided".into(),
            data: json!({}),
        })
    });
    cx.run_until_parked();
    state.read_with(cx, |state, _| assert_eq!(state.user_trust(), None));
}

#[gpui::test]
fn declining_the_users_file_decides_on_the_digest_read(cx: &mut gpui::TestAppContext) {
    let hub = hub(cx);
    let api = fake();
    *api.review.borrow_mut() = Some(reviewed("needs_review", "one"));
    let state = cx.new(|cx| GeneralState::new(hub, api.clone(), Some("proj_a".into()), cx));
    cx.run_until_parked();

    // The file changed meanwhile: the daemon refuses, the new review shows.
    state.update(cx, |state, cx| state.decline(Layer::User, cx));
    *api.review.borrow_mut() = Some(reviewed("needs_review", "two"));
    api.reply(Err("stale digest".into()));
    cx.run_until_parked();
    assert_eq!(api.sent(Method::Decide).len(), 1);
    assert_eq!(api.sent(Method::Decide)[0]["digest"], "one");
    state.read_with(cx, |state, _| {
        assert_eq!(state.user_trust(), Some(TrustState::NeedsReview));
        assert_eq!(
            state.review(Layer::User).notice.as_deref(),
            Some(STALE_REVIEW_NOTICE)
        );
    });

    state.update(cx, |state, cx| state.decline(Layer::User, cx));
    *api.review.borrow_mut() = Some(reviewed("declined", "two"));
    api.reply(Ok(reviewed("declined", "two")));
    cx.run_until_parked();
    assert_eq!(api.sent(Method::Decide)[1]["digest"], "two");
    assert_eq!(api.sent(Method::Decide)[1]["trusted"], false);
    state.read_with(cx, |state, _| {
        assert_eq!(state.user_trust(), Some(TrustState::Declined));
    });
}
