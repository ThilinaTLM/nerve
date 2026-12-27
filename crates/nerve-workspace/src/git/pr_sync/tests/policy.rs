use nerve_contracts::{ConversationReference, ConversationReferenceRelationship};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

use super::super::{
    PrDemand, RateBudget, WatchRegistry, created_pr_reference, diff_prs, next_pr_probe,
    policy::ProbeInput, rate_limit_backoff, retain_prs,
};
use super::{demand, pr};

fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
    pairs
        .iter()
        .map(|(name, value)| {
            (
                HeaderName::from_static(name),
                HeaderValue::from_static(value),
            )
        })
        .collect()
}

#[test]
fn cadence_tiers_merge_demand_and_signals_respect_backoff() {
    let prs = [pr(1, "OPEN", "feature")];
    let base = || ProbeInput {
        now: 100_000,
        last_probe: Some(100_000),
        prs: &prs,
        ..ProbeInput::default()
    };
    let (shown, hidden) = ([demand(&[1])], [demand(&[])]);
    let at = |input: ProbeInput<'_>| next_pr_probe(&input).repo_at;
    assert_eq!(at(base()), None);
    let mut input = base();
    input.demands = &hidden;
    assert_eq!(at(input), Some(160_000));
    let mut input = base();
    input.awaiting_since = Some(100_000);
    assert_eq!(at(input), Some(110_000));
    let mut input = base();
    input.awaiting_since = Some(0);
    assert_eq!(at(input), Some(130_000));
    let mut input = base();
    input.signal_at = Some(100_000);
    input.backoff_until = Some(200_000);
    assert_eq!(at(input), Some(200_000));
    let mut input = base();
    input.demands = &shown;
    input.budget = Some((10, 100));
    assert_eq!(next_pr_probe(&input).checks_interval, 40_000);
    let mut input = base();
    input.demands = &shown;
    input.poll_interval_ms = 90_000;
    assert_eq!(at(input), Some(190_000));
}

#[test]
fn rate_limits_back_off_and_respect_retry_and_reset() {
    assert_eq!(rate_limit_backoff(0, 0, &HeaderMap::new()), 60_000);
    assert_eq!(rate_limit_backoff(0, 2, &HeaderMap::new()), 240_000);
    let retry = headers(&[("retry-after", "120")]);
    assert_eq!(rate_limit_backoff(0, 0, &retry), 120_000);
    let date = headers(&[("retry-after", "Thu, 01 Jan 1970 00:03:00 GMT")]);
    assert_eq!(rate_limit_backoff(0, 0, &date), 180_000);
    let reset = headers(&[("x-ratelimit-remaining", "0"), ("x-ratelimit-reset", "300")]);
    assert_eq!(rate_limit_backoff(0, 0, &reset), 300_000);
}

#[test]
fn the_registry_replaces_and_releases_connection_demand() {
    let mut registry = WatchRegistry::default();
    registry.sync("a", "repo", demand(&[1]));
    registry.sync("b", "repo", demand(&[1]));
    registry.sync("a", "repo", PrDemand::default());
    assert_eq!(registry.demands("repo").len(), 2);
    registry.clear("a", None);
    assert_eq!(registry.demands("repo"), vec![demand(&[1])]);
    registry.clear("b", Some("repo"));
    assert!(registry.is_empty());
}

#[test]
fn retention_keeps_open_tabs_and_the_latest_of_each_branch() {
    let prs = [
        pr(1, "CLOSED", "feature"),
        pr(2, "MERGED", "feature"),
        pr(3, "OPEN", "other"),
    ];
    let numbers = |demands: &[PrDemand]| {
        retain_prs(&prs, demands)
            .iter()
            .map(|pr| pr.number)
            .collect::<Vec<_>>()
    };
    let branch = PrDemand {
        branch: Some("feature".into()),
        ..demand(&[])
    };
    // Of equal ages, the first listed is the latest.
    assert_eq!(numbers(&[branch]), vec![3, 1]);
    assert_eq!(numbers(&[demand(&[1])]), vec![3, 1]);
    assert_eq!(numbers(&[]), vec![3]);
    assert_eq!(diff_prs(&prs, &prs), Default::default());
    assert_eq!(diff_prs(&prs, &prs[..1]).removed, vec![2, 3]);
}

#[test]
fn the_open_set_stays_bounded_and_keeps_watched_ones() {
    let prs: Vec<_> = (1..=110).map(|number| pr(number, "OPEN", "x")).collect();
    let kept = retain_prs(&prs, &[demand(&[110])]);
    assert_eq!(kept.len(), 100);
    assert!(kept.iter().any(|pr| pr.number == 110));
}

#[test]
fn the_shared_budget_blocks_escalates_and_spaces_cycles() {
    let mut budget = RateBudget::default();
    assert_eq!(budget.reserve(1_000), 1_000);
    assert_eq!(budget.reserve(1_000), 1_250);
    assert_eq!(budget.reserve(1_000), 1_500);
    let retry = headers(&[("retry-after", "30")]);
    assert_eq!(budget.limited(10_000, &retry), 70_000);
    assert_eq!(budget.blocked_until(20_000), 70_000);
    assert_eq!(budget.reserve(20_000), 70_000);
    assert_eq!(budget.limited(70_000, &HeaderMap::new()), 190_000);
    budget.succeeded();
    assert_eq!(budget.limited(200_000, &HeaderMap::new()), 260_000);
    assert_eq!(budget.blocked_until(300_000), 0);
}

#[test]
fn the_budget_is_low_near_the_limit_until_reset() {
    let mut budget = RateBudget::default();
    budget.observe(&headers(&[
        ("x-ratelimit-remaining", "100"),
        ("x-ratelimit-limit", "5000"),
        ("x-ratelimit-reset", "2000"),
    ]));
    assert!(budget.low(1_000_000));
    assert!(!budget.low(2_000_001));
    let spent = headers(&[("x-ratelimit-remaining", "0"), ("x-ratelimit-reset", "500")]);
    assert_eq!(budget.limited(100_000, &spent), 500_000);
}

#[test]
fn created_references_match_remotes_by_owner_and_repo() {
    let reference = |relationship, url: &str| ConversationReference {
        provider: "github".into(),
        resource_key: "github.com/a/b/pull/4".into(),
        kind: "pull_request".into(),
        relationship,
        url: Some(url.into()),
        container: "A/B".into(),
        identifier: "4".into(),
    };
    use ConversationReferenceRelationship::{Created, Referenced};
    let url = "https://github.com/A/B/pull/4";
    let created = created_pr_reference(&reference(Created, url)).expect("a pull request");
    assert_eq!(created.number, 4);
    assert!(created.matches("github.com/a/b"));
    assert!(!created.matches("github.com/other/b"));
    assert!(!created.matches("enterprise.example/a/b"));
    assert_eq!(created_pr_reference(&reference(Referenced, url)), None);
    let issue = "https://github.com/A/B/issues/4";
    assert_eq!(created_pr_reference(&reference(Created, issue)), None);
}
