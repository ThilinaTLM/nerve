//! Cases of the reference's `protocol/test/streams`.

use nerve_contracts::{Coalescing, Delivery, EventEnvelope, EventSpec, Guard, NotifyEvent};
use serde_json::{Value, json};

use super::*;

fn event(seq: u64) -> EventEnvelope {
    EventEnvelope {
        seq,
        id: format!("evt_{seq}"),
        ts: "2026-01-01T00:00:00.000Z".into(),
        type_: "conversation.event".into(),
        data: json!({}),
    }
}

fn seqs(chunks: Vec<Vec<EventEnvelope>>) -> Vec<Vec<u64>> {
    chunks
        .iter()
        .map(|chunk| chunk.iter().map(|event| event.seq).collect())
        .collect()
}

#[test]
fn batches_split_by_count_bytes_and_gaps() {
    let five = (1..=5).map(event).collect();
    assert_eq!(
        seqs(chunk(five, 2, usize::MAX)),
        [vec![1, 2], vec![3, 4], vec![5]]
    );
    let three = (1..=3).map(event).collect::<Vec<_>>();
    let one = serde_json::to_string(&three[0]).unwrap().len();
    assert_eq!(
        seqs(chunk(three.clone(), 10, one * 2)),
        [vec![1, 2], vec![3]]
    );
    assert_eq!(seqs(chunk(three, 10, 1)), [vec![1], vec![2], vec![3]]);
    let gap = vec![event(1), event(2), event(5)];
    assert_eq!(seqs(chunk(gap, 10, usize::MAX)), [vec![1, 2], vec![5]]);
    assert!(chunk(Vec::new(), 10, 1).is_empty());
}

const OUTPUT: EventSpec = EventSpec {
    name: "task.output",
    delivery: Delivery::Ephemeral,
    supersedable: false,
    scope: &["taskId", "stream"],
    coalescing: Some(Coalescing::ConcatDelta {
        field: "text",
        offset_field: Some("offset"),
        max_chars: 10,
    }),
    guard: Guard::Public,
};

fn output(id: &str, task: &str, offset: u64, text: &str) -> NotifyEvent {
    NotifyEvent {
        id: id.into(),
        ts: "2026-07-18T00:00:00.000Z".into(),
        type_: "task.output".into(),
        data: json!({ "taskId": task, "stream": "stdout", "offset": offset, "text": text }),
    }
}

fn texts(events: &[NotifyEvent]) -> Vec<(Value, Value)> {
    events
        .iter()
        .map(|e| (e.data["offset"].clone(), e.data["text"].clone()))
        .collect()
}

#[test]
fn deltas_join_only_when_adjacent_and_small() {
    let mut buffer = NoticeBuffer::default();
    buffer.push(output("evt_1", "a", 3, "abc"), &OUTPUT);
    buffer.push(output("evt_2", "a", 6, "def"), &OUTPUT);
    buffer.push(output("evt_3", "a", 10, "gap"), &OUTPUT);
    buffer.push(output("evt_4", "b", 13, "other"), &OUTPUT);
    let taken = buffer.take();
    let ids: Vec<&str> = taken.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(ids, ["evt_2", "evt_3", "evt_4"]);
    assert_eq!(texts(&taken[..1]), [(json!(3), json!("abcdef"))]);
    assert!(buffer.take().is_empty());

    buffer.push(output("evt_1", "a", 0, "123456"), &OUTPUT);
    buffer.push(output("evt_2", "a", 6, "78901"), &OUTPUT);
    assert_eq!(buffer.len(), 2);
}

#[test]
fn live_events_are_kept_per_stream_in_arrival_order() {
    let mut buffer = LiveBuffer::default();
    buffer.push("a", event(1));
    buffer.push("b", event(4));
    buffer.push("a", event(2));
    assert_eq!(buffer.len(), 3);
    let taken = buffer.take();
    let streams: Vec<(String, Vec<u64>)> = taken
        .into_iter()
        .map(|(stream, events)| (stream, events.iter().map(|e| e.seq).collect()))
        .collect();
    assert_eq!(streams, [("a".into(), vec![1, 2]), ("b".into(), vec![4])]);
    assert!(buffer.is_empty());
    assert_eq!(buffer.bytes(), 0);
}
