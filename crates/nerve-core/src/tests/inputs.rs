use super::*;

fn inputs(sequences: &[u64]) -> Vec<QueuedInput> {
    let row = |sequence: &u64| {
        serde_json::from_value(json!({
            "inputId": format!("in_{sequence}"), "conversationId": "conv",
            "acceptanceSequence": sequence, "source": "user", "senderConversationId": null,
            "content": "text", "deliveryTarget": "next_turn", "targetExecutionId": null,
            "wakeWhenIdle": true, "acceptedAt": "2027-01-02T10:00:00.000Z",
        }))
        .unwrap()
    };
    sequences.iter().map(row).collect()
}

#[test]
fn a_queued_compaction_keeps_its_place_among_the_inputs() {
    let step = |before| Next::Step { before };
    for (compaction, queue, step_due, expected) in [
        // Without one, every input goes into the next step.
        (None, &[1, 2][..], false, step(None)),
        (None, &[], false, step(None)),
        // Inputs ahead get a step of their own, without those behind.
        (Some(2), &[1, 2], false, step(Some(2))),
        // Nothing is ahead: it runs now.
        (Some(2), &[2, 3], false, Next::Compact),
        (Some(2), &[], false, Next::Compact),
        // Delivered inputs are answered first, even when none is left in the queue.
        (Some(2), &[], true, step(Some(2))),
        (Some(2), &[2, 3], true, step(Some(2))),
    ] {
        assert_eq!(
            next(compaction, &inputs(queue), step_due),
            expected,
            "{compaction:?} {queue:?} {step_due}"
        );
    }
}
