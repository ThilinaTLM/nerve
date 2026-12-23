use std::collections::HashSet;

use super::*;

#[test]
fn generated_transcript_has_the_rows_asked_for_with_unique_keys() {
    let mut transcript = Transcript::new(Vec::new(), None);
    for event in generate(300) {
        transcript.append(event);
    }
    assert!(transcript.len() >= 300, "{} rows", transcript.len());
    let keys: HashSet<_> = transcript.rows().iter().map(|r| r.key.clone()).collect();
    assert_eq!(keys.len(), transcript.len());
}

#[test]
fn a_simulated_run_streams_into_rows_and_settles_them() {
    let history = generate(14);
    let head = history.last().map(event_id);
    let mut transcript = Transcript::new(Vec::new(), None);
    for event in &history {
        transcript.append(event.clone());
    }
    let before = transcript.len();
    let mut simulation = Simulation::new(history.len() as u64 + 1, head);
    let mut streamed_rows = 0;
    // One whole cycle: until the closing stored message.
    loop {
        let step = simulation.next();
        let closing = matches!(&step.action, Action::Event(e) if matches!(&**e, ConversationEvent::AssistantMessage { id, .. } if id.starts_with("evt_sim_b_")));
        match step.action {
            Action::Live(delta) => {
                transcript.apply_live(delta);
            }
            Action::Event(event) => {
                transcript.append(*event);
            }
            Action::ToolState(call) => {
                transcript.set_tool_state(*call);
            }
        }
        streamed_rows = streamed_rows.max(transcript.len());
        if closing {
            break;
        }
    }
    // user + thinking + text + bash + closing text, and nothing left as a draft.
    assert_eq!(transcript.len(), before + 5);
    assert!(streamed_rows >= transcript.len());
}
