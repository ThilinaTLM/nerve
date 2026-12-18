use super::*;

fn ms(value: u64) -> Duration {
    Duration::from_millis(value)
}

#[test]
fn current_profile_reflects_a_burst_without_registering_events() {
    let mut budget = MotionBudget::new();
    for _ in 0..20 {
        assert_eq!(budget.current_profile(ms(1000)), MotionProfile::Standard);
    }
    for _ in 0..MINIMAL_THRESHOLD {
        budget.claim(ms(1000));
    }
    assert_eq!(budget.current_profile(ms(1000)), MotionProfile::Minimal);
}

#[test]
fn returns_to_standard_after_the_cooldown() {
    let mut budget = MotionBudget::new();
    for _ in 0..COMPACT_THRESHOLD {
        budget.claim(ms(1000));
    }
    assert_eq!(budget.current_profile(ms(1000)), MotionProfile::Compact);
    assert_eq!(
        budget.current_profile(ms(1000) + COOLDOWN),
        MotionProfile::Standard
    );
}

#[test]
fn tiers_by_events_within_the_burst_window() {
    let mut budget = MotionBudget::new();
    let tiers: Vec<_> = (0..9).map(|_| budget.claim(ms(0))).collect();
    assert_eq!(tiers[..3], [MotionProfile::Standard; 3]);
    assert_eq!(tiers[3..8], [MotionProfile::Compact; 5]);
    assert_eq!(tiers[8], MotionProfile::Minimal);
}

#[test]
fn spaced_events_never_escalate() {
    let mut budget = MotionBudget::new();
    // 100 ms apart: each leaves the 160 ms window before the fourth arrives.
    for index in 0..30 {
        assert_eq!(budget.claim(ms(index * 100)), MotionProfile::Standard);
    }
}

#[test]
fn a_burst_stays_dense_until_the_cooldown() {
    let mut budget = MotionBudget::new();
    budget.allocate_batch(ms(0), COMPACT_THRESHOLD);
    // The window empties, but the burst is still cooling down.
    assert_eq!(budget.claim(ms(200)), MotionProfile::Compact);
    assert_eq!(budget.claim(ms(500)), MotionProfile::Standard);
}

#[test]
fn compact_batches_stagger_by_12ms_capped_at_60() {
    let mut budget = MotionBudget::new();
    let allocation = budget.allocate_batch(ms(0), 8);
    assert_eq!(allocation.profile, MotionProfile::Compact);
    let delays: Vec<u64> = allocation
        .delays
        .iter()
        .map(|d| d.as_millis() as u64)
        .collect();
    assert_eq!(delays, [0, 12, 24, 36, 48, 60, 60, 60]);
}

#[test]
fn standard_and_minimal_batches_have_no_stagger() {
    let mut budget = MotionBudget::new();
    assert!(
        budget
            .allocate_batch(ms(0), 3)
            .delays
            .iter()
            .all(Duration::is_zero)
    );
    let mut budget = MotionBudget::new();
    let allocation = budget.allocate_batch(ms(0), 12);
    assert_eq!(allocation.profile, MotionProfile::Minimal);
    assert!(allocation.delays.iter().all(Duration::is_zero));
}

#[test]
fn an_empty_batch_is_standard_and_registers_nothing() {
    let mut budget = MotionBudget::new();
    let allocation = budget.allocate_batch(ms(0), 0);
    assert_eq!(allocation.profile, MotionProfile::Standard);
    assert!(allocation.delays.is_empty());
}

fn keys(
    ledger: &mut EntranceLedger<&'static str>,
    scope: &str,
    rows: &[(&'static str, bool)],
) -> Vec<&'static str> {
    let mut found: Vec<_> = ledger.project(scope, ms(0), rows).into_keys().collect();
    found.sort_unstable();
    found
}

#[test]
fn ledger_seeds_the_first_projection_without_motion() {
    let mut ledger = EntranceLedger::new();
    assert!(keys(&mut ledger, "c1", &[("a", true), ("b", true)]).is_empty());
    assert_eq!(
        keys(&mut ledger, "c1", &[("a", true), ("b", true), ("c", true)]),
        ["c"]
    );
}

#[test]
fn ledger_skips_ineligible_rows_for_good() {
    let mut ledger = EntranceLedger::new();
    keys(&mut ledger, "c1", &[("a", true)]);
    assert!(keys(&mut ledger, "c1", &[("a", true), ("b", false)]).is_empty());
    // Once seen, a row never becomes new, even if it turns eligible.
    assert!(keys(&mut ledger, "c1", &[("a", true), ("b", true)]).is_empty());
}

#[test]
fn ledger_claims_once() {
    let mut ledger = EntranceLedger::new();
    ledger.project("c1", ms(0), &[("a", true)]);
    let pending = ledger.project("c1", ms(0), &[("a", true), ("b", true)]);
    let token = pending["b"].token;
    assert!(!ledger.claim(&"b", token + 1));
    assert!(ledger.claim(&"b", token));
    assert!(!ledger.claim(&"b", token));
    assert!(
        ledger
            .project("c1", ms(0), &[("a", true), ("b", true)])
            .is_empty()
    );
}

#[test]
fn ledger_drops_entrances_of_rows_that_left_and_resets_per_scope() {
    let mut ledger = EntranceLedger::new();
    ledger.project("c1", ms(0), &[("a", true)]);
    ledger.project("c1", ms(0), &[("a", true), ("b", true)]);
    assert!(keys(&mut ledger, "c1", &[("a", true)]).is_empty());
    assert!(!ledger.claim(&"b", 1));
    // A new scope is seeded again.
    assert!(keys(&mut ledger, "c2", &[("a", true), ("z", true)]).is_empty());
}

#[test]
fn ledger_allocates_a_burst_through_the_budget() {
    let mut ledger = EntranceLedger::new();
    ledger.project("c1", ms(0), &[]);
    let rows: Vec<_> = ["a", "b", "c", "d", "e"]
        .into_iter()
        .map(|k| (k, true))
        .collect();
    let pending = ledger.project("c1", ms(0), &rows);
    assert!(
        pending
            .values()
            .all(|e| e.profile == MotionProfile::Compact)
    );
    assert_eq!(pending["a"].delay, Duration::ZERO);
    assert_eq!(pending["e"].delay, ms(48));
}
