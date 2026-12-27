use super::*;

#[test]
fn blocks_a_key_and_doubles_the_block_on_repeat() {
    let limiter = FailureLimiter::new(2, 100, Duration::from_secs(600));
    let start = Instant::now();
    limiter.record_failure("a", start);
    assert_eq!(limiter.check("a", start), None);
    limiter.record_failure("a", start);
    assert_eq!(limiter.check("a", start), Some(30));
    assert_eq!(limiter.check("b", start), None);

    let later = start + Duration::from_secs(31);
    assert_eq!(limiter.check("a", later), None);
    limiter.record_failure("a", later);
    limiter.record_failure("a", later);
    assert_eq!(limiter.check("a", later), Some(60));
    limiter.record_success("a");
    assert_eq!(limiter.check("a", later), None);
}

#[test]
fn the_global_limit_blocks_every_key() {
    let limiter = FailureLimiter::new(100, 2, Duration::from_secs(600));
    let now = Instant::now();
    limiter.record_failure("a", now);
    limiter.record_failure("b", now);
    assert_eq!(limiter.check("c", now), Some(30));
}

#[test]
fn the_block_doubles_from_the_base() {
    let limiter = FailureLimiter::new(2, 100, Duration::from_secs(1));
    let start = Instant::now();
    limiter.record_failure("a", start);
    limiter.record_failure("a", start);
    let first = limiter.check("a", start).unwrap();
    let later = start + Duration::from_secs(first + 1);
    assert_eq!(limiter.check("a", later), None);
    limiter.record_failure("a", later);
    limiter.record_failure("a", later);
    assert_eq!(limiter.check("a", later), Some(first * 2));
}
