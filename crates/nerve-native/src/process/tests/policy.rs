use super::{OutputOverflow, RequestedOutputPolicy, RequestedPolicy, ResourcePolicy};

#[test]
fn normalizes_output_defaults_and_limits() {
    let policy = ResourcePolicy::normalize(RequestedPolicy {
        output: Some(RequestedOutputPolicy {
            total_bytes: Some(2048.0),
            overflow: Some("terminate".to_string()),
            ..Default::default()
        }),
        ..Default::default()
    })
    .expect("policy should normalize");
    assert_eq!(policy.output.queue_bytes, 1024 * 1024);
    assert_eq!(policy.output.batch_bytes, 256 * 1024);
    assert_eq!(policy.output.total_bytes, Some(2048));
    assert_eq!(policy.output.overflow, Some(OutputOverflow::Terminate));
}

#[test]
fn rejects_unsafe_or_incomplete_limits() {
    assert!(
        ResourcePolicy::normalize(RequestedPolicy {
            memory_bytes: Some(f64::NAN),
            ..Default::default()
        })
        .is_err()
    );
    assert!(
        ResourcePolicy::normalize(RequestedPolicy {
            output: Some(RequestedOutputPolicy {
                total_bytes: Some(10.0),
                ..Default::default()
            }),
            ..Default::default()
        })
        .is_err()
    );
}
