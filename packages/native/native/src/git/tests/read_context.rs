use super::*;
#[test]
fn result_bound_is_explicit_and_cancellation_is_checked_between_records() {
    let token = CancellationToken::default();
    let context = ReadContext::bounded(&token);
    context.account(16 * 1024 * 1024).unwrap();
    assert_eq!(
        context.account(1).unwrap_err().kind,
        ErrorKind::LimitExceeded
    );
    token.cancel();
    assert_eq!(context.account(0).unwrap_err().kind, ErrorKind::Cancelled);
    assert_eq!(context.walk_step().unwrap_err().kind, ErrorKind::Cancelled);
}
#[test]
fn revision_walk_budget_is_aggregate_and_never_truncates() {
    let token = CancellationToken::default();
    let context = ReadContext::bounded(&token);
    for _ in 0..1_000_000 {
        context.walk_step().unwrap();
    }
    assert_eq!(
        context.walk_step().unwrap_err().kind,
        ErrorKind::LimitExceeded
    );
}
