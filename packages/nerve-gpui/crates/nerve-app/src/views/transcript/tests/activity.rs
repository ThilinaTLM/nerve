use super::*;
use crate::transcript::activity::{ElapsedClock, RetryClock};

fn active() -> RunActivityView {
    RunActivityView {
        mounted: true,
        open: true,
        kind: RunActivityKind::Retry,
        label_key: None,
        label: None,
        tone: ActivityTone::Warning,
        retry: Some(RetryClock {
            retry_at_ms: Some(10_000),
            delay_ms: 8_000,
            attempt: 2,
            max_retries: 5,
        }),
        elapsed: Some(ElapsedClock {
            since_ms: 0,
            after_ms: 3_000,
        }),
        pending: Vec::new(),
        spinner_rate: 1.,
        retry_eligible: false,
        continuable: false,
    }
}

#[test]
fn ticks_that_change_nothing_visible_compare_equal() {
    let view = active();
    // Within one second the label and elapsed text stay; the ring moves in
    // 1/64 steps (125 ms of an 8 s delay), so 20 ms apart is the same frame.
    assert_eq!(shown(&view, 6_500), shown(&view, 6_510));
    assert_ne!(shown(&view, 6_500), shown(&view, 7_000));
}
