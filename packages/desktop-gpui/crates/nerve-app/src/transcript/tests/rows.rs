use super::*;

#[test]
fn an_output_ring_keeps_the_last_bytes_on_a_char_boundary() {
    let mut ring = OutputRing::default();
    ring.push("é");
    for _ in 0..LIVE_OUTPUT_LIMIT {
        ring.push("é");
    }
    assert!(ring.text().len() <= LIVE_OUTPUT_LIMIT);
    assert!(ring.text().len() >= LIVE_OUTPUT_LIMIT - 1);
    assert!(ring.truncated());
    assert!(ring.text().chars().all(|c| c == 'é'));
}

#[test]
fn live_output_keeps_each_stream_and_the_combined_order() {
    let mut output = LiveOutput::default();
    output.push(Some("stdout"), "a");
    output.push(Some("stderr"), "b");
    output.push(None, "c");
    assert_eq!(output.combined().text(), "abc");
    assert_eq!(output.stream("stdout").unwrap().text(), "a");
    assert_eq!(output.stream("stderr").unwrap().text(), "b");
}
