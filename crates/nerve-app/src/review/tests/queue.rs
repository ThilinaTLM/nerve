use nerve_client::contracts::{
    ConfigurationReviewTargetKind as Kind, ConfigurationReviewTargetScope as Scope,
};
use serde_json::json;

use super::*;

fn target(id: &str) -> Target {
    Target {
        id: id.into(),
        kind: Kind::AgentProfile,
        project_id: None,
        scope: Scope::User,
    }
}

fn review(id: &str, digest: &str) -> Detail {
    serde_json::from_value(json!({
        "target": target(id), "name": id, "kindLabel": "Sub-agent profile",
        "state": "needs_review", "changedSinceDecision": false,
        "items": [], "sources": [], "digest": digest,
    }))
    .unwrap()
}

/// Opens on `ids` and answers the first read.
fn open(ids: &[&str], start: usize) -> Queue {
    let mut queue = Queue::default();
    let load = queue.start(ids.iter().map(|id| target(id)).collect(), start);
    answer(&mut queue, load);
    queue
}

fn answer(queue: &mut Queue, load: Option<Load>) {
    if let Some(load) = load {
        let detail = review(&load.target.id, &format!("sha256:{}", load.target.id));
        queue.loaded(load.request, Ok(detail));
    }
}

fn name(queue: &Queue) -> Option<&str> {
    queue.review.as_ref().map(|r| r.name.as_str())
}

#[test]
fn keeps_the_order_drops_duplicates_and_starts_where_asked() {
    let mut queue = open(&["a", "b", "a", "c"], 1);
    let ids: Vec<_> = queue.entries.iter().map(|e| e.target.id.as_str()).collect();
    assert_eq!(ids, ["a", "b", "c"]);
    assert_eq!(name(&queue), Some("b"));
    let load = queue.previous();
    answer(&mut queue, load);
    assert_eq!(name(&queue), Some("a"));
    assert_eq!(queue.previous(), None);
}

#[test]
fn not_now_moves_on_without_deciding_and_closes_after_the_last() {
    let mut queue = open(&["a", "b"], 0);
    let load = queue.skip();
    answer(&mut queue, load);
    assert_eq!(name(&queue), Some("b"));
    assert_eq!(queue.skip(), None);
    assert!(!queue.is_open());
}

#[test]
fn a_decision_covers_the_digest_shown_and_moves_on() {
    let mut queue = open(&["a", "b"], 0);
    let decision = queue.decide(true).unwrap();
    assert_eq!(decision.params.digest, "sha256:a");
    assert!(decision.params.trusted);
    // Only one decision at a time.
    assert_eq!(queue.decide(false), None);
    let load = queue.decided(decision.request, Outcome::Decided);
    answer(&mut queue, load);
    let decision = queue.decide(false).unwrap();
    assert_eq!(decision.params.target, target("b"));
    assert!(!decision.params.trusted);
    queue.decided(decision.request, Outcome::Decided);
    assert!(!queue.is_open());
}

#[test]
fn a_stale_digest_shows_the_new_review_with_a_notice() {
    let mut queue = open(&["a"], 0);
    let decision = queue.decide(true).unwrap();
    let outcome = refusal(
        "The item changed.".into(),
        "sha256:a",
        Some(review("a", "sha256:new")),
    );
    queue.decided(decision.request, outcome);
    assert!(queue.is_open() && !queue.busy);
    assert_eq!(queue.notice.as_deref(), Some(STALE_REVIEW_NOTICE));
    assert_eq!(queue.review.as_ref().unwrap().digest, "sha256:new");
    // The next decision covers the new content.
    assert_eq!(queue.decide(true).unwrap().params.digest, "sha256:new");
}

#[test]
fn a_refusal_with_unchanged_content_shows_the_error() {
    let mut queue = open(&["a"], 0);
    let decision = queue.decide(true).unwrap();
    let outcome = refusal(
        "The item changed.".into(),
        "sha256:a",
        Some(review("a", "sha256:a")),
    );
    queue.decided(decision.request, outcome);
    assert_eq!(queue.notice, None);
    assert_eq!(queue.error.as_deref(), Some("The item changed."));
}

#[test]
fn a_failed_read_shows_the_error_and_retry_reads_again() {
    let mut queue = Queue::default();
    let load = queue.start(vec![target("a"), target("b")], 0).unwrap();
    queue.loaded(load.request, Err("offline".into()));
    assert_eq!(queue.error.as_deref(), Some("offline"));
    assert!(!queue.loading);
    let load = queue.reload();
    answer(&mut queue, load);
    assert_eq!(name(&queue), Some("a"));
}

#[test]
fn answers_after_closing_or_moving_on_are_ignored() {
    let mut queue = Queue::default();
    let first = queue.start(vec![target("a"), target("b")], 0).unwrap();
    let second = queue.next().unwrap();
    queue.loaded(first.request, Ok(review("a", "x")));
    assert_eq!(queue.review, None);
    queue.close();
    queue.loaded(second.request, Ok(review("b", "x")));
    assert!(!queue.is_open() && queue.review.is_none());
}

#[test]
fn the_previous_item_stays_until_the_next_arrives_and_cannot_be_decided() {
    let mut queue = open(&["a", "b"], 0);
    let load = queue.select(1);
    assert!(queue.loading);
    assert_eq!(name(&queue), Some("a"));
    assert_eq!(queue.decide(true), None);
    answer(&mut queue, load);
    assert_eq!(queue.decide(true).unwrap().params.target, target("b"));
    // Nor can the user leave while the decision is saved.
    assert_eq!(queue.select(0), None);
    assert_eq!(queue.previous(), None);
    assert_eq!(queue.skip(), None);
    assert!(queue.is_open() && queue.busy);
}

#[test]
fn it_goes_round_to_untouched_items_and_not_to_skipped_ones() {
    let mut queue = open(&["a", "b", "c"], 1);
    let load = queue.skip();
    answer(&mut queue, load);
    assert_eq!(name(&queue), Some("c"));
    let decision = queue.decide(false).unwrap();
    let load = queue.decided(decision.request, Outcome::Decided);
    answer(&mut queue, load);
    assert_eq!(name(&queue), Some("a"));
    let decided: Vec<_> = queue.entries.iter().map(|e| e.trusted).collect();
    assert_eq!(decided, [None, None, Some(false)]);
    assert_eq!(queue.undecided(), 2);
    let decision = queue.decide(true).unwrap();
    queue.decided(decision.request, Outcome::Decided);
    assert!(!queue.is_open());
}

#[test]
fn describing_an_item_names_it_in_the_list_only() {
    let mut queue = open(&["a", "b"], 0);
    queue.describe(review("b", "sha256:b"));
    queue.describe(review("a", "sha256:newer"));
    queue.describe(review("gone", "sha256:gone"));
    assert!(queue.entries.iter().all(|e| e.review.is_some()));
    assert_eq!(queue.decide(true).unwrap().params.digest, "sha256:a");
}
