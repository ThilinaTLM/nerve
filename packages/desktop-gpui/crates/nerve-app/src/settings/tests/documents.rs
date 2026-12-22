use gpui::{Entity, TestAppContext};
use serde_json::{Value, json};

use super::*;
use crate::settings::api::fake::{FakeApi, fake, hub};
use crate::settings::item_review::STALE_REVIEW_NOTICE;

fn documents(
    project: Option<&str>,
    api: &Rc<FakeApi>,
    cx: &mut TestAppContext,
) -> (Entity<Hub>, Entity<AgentDocuments>) {
    let hub = hub(cx);
    let (h, api, project) = (hub.clone(), api.clone(), project.map(str::to_string));
    let documents = cx.new(|cx| AgentDocuments::new(h, api, project, cx));
    cx.run_until_parked();
    (hub, documents)
}

fn reviewed(state: &str, digest: &str) -> Value {
    json!({
        "target": { "kind": "agent-preferences", "scope": "user", "id": "agent.json" },
        "name": "agent.json", "kindLabel": "Agent settings",
        "state": state, "changedSinceDecision": true,
        "items": [], "sources": [], "digest": digest,
    })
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
fn the_users_file_is_reviewed_and_locks_nothing(cx: &mut TestAppContext) {
    let api = fake();
    *api.review.borrow_mut() = Some(reviewed("needs_review", "one"));
    // A window without a project.
    let (hub, documents) = documents(None, &api, cx);
    documents.read_with(cx, |d, cx| {
        assert_eq!(d.trust(Layer::User, cx), Some(TrustState::NeedsReview));
        let review = d.review(Layer::User).expect("a review").read(cx);
        assert!(review.changed_since_decision());
        assert!(!d.locked() && d.document(Layer::Project).is_none());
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
    documents.read_with(cx, |d, cx| assert_eq!(d.trust(Layer::User, cx), None));
}

#[gpui::test]
fn declining_the_users_file_decides_on_the_digest_read(cx: &mut TestAppContext) {
    let api = fake();
    *api.review.borrow_mut() = Some(reviewed("needs_review", "one"));
    let (_, documents) = documents(Some("proj_a"), &api, cx);
    let notice = |cx: &mut TestAppContext| {
        documents.read_with(cx, |d, cx| {
            let review = d.review(Layer::User).expect("a review").read(cx);
            (
                d.trust(Layer::User, cx),
                review.notice().map(str::to_string),
            )
        })
    };

    // The file changed meanwhile: the daemon refuses, the new review shows.
    documents.update(cx, |d, cx| d.decline(Layer::User, cx));
    *api.review.borrow_mut() = Some(reviewed("needs_review", "two"));
    api.reply(Err("stale digest".into()));
    cx.run_until_parked();
    assert_eq!(api.sent(Method::Decide).len(), 1);
    assert_eq!(api.sent(Method::Decide)[0]["digest"], "one");
    assert_eq!(
        notice(cx),
        (
            Some(TrustState::NeedsReview),
            Some(STALE_REVIEW_NOTICE.to_string())
        )
    );

    documents.update(cx, |d, cx| d.decline(Layer::User, cx));
    *api.review.borrow_mut() = Some(reviewed("declined", "two"));
    api.reply(Ok(reviewed("declined", "two")));
    cx.run_until_parked();
    assert_eq!(api.sent(Method::Decide)[1]["digest"], "two");
    assert_eq!(api.sent(Method::Decide)[1]["trusted"], false);
    assert_eq!(notice(cx), (Some(TrustState::Declined), None));
}

#[gpui::test]
fn a_held_user_file_shows_what_is_in_effect_and_is_not_saved(cx: &mut TestAppContext) {
    let api = fake();
    *api.review.borrow_mut() = Some(reviewed("needs_review", "one"));
    // The fake's inherited settings are empty, its user file too.
    let (_, documents) = documents(Some("proj_a"), &api, cx);
    documents.read_with(cx, |d, _| {
        assert!(d.user_locked() && !d.locked());
        assert_eq!(d.overrides(Layer::User), Some(&json!({})));
    });
    let save = documents.update(cx, |d, cx| {
        d.save(
            Layer::User,
            json!({ "permissionRuleSetId": "x" }),
            Vec::new(),
            cx,
        )
    });
    cx.run_until_parked();
    assert!(!cx.foreground_executor().block_test(save));
    assert!(api.sent(Method::AgentSave).is_empty());
    documents.read_with(cx, |d, _| {
        assert_eq!(d.error(Layer::User), Some(HELD_UNSAVED_MESSAGE));
    });
    // The project's file is still saved.
    documents.update(cx, |d, cx| {
        d.save(Layer::Project, json!({}), Vec::new(), cx).detach()
    });
    cx.run_until_parked();
    assert_eq!(api.sent(Method::AgentSave).len(), 1);
}
