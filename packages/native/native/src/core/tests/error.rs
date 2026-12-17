use super::*;
#[test]
fn envelope_bounds_unicode_and_does_not_infer_retryability() {
    let error = ErrorDetail::new(ErrorKind::Io, "🦀".repeat(2000), false);
    assert!(error.message.len() <= 4096);
    assert!(error.message.ends_with("..."));
    assert!(!error.retryable);
    assert_eq!(error.category.as_str(), "io");
    assert_eq!(
        ErrorDetail::new(ErrorKind::LimitExceeded, "capacity", true).message,
        "capacity"
    );
}
