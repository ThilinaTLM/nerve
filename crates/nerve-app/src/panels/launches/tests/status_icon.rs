use super::*;

#[test]
fn active_states_animate_and_failures_are_destructive() {
    let running = look(Some(LaunchStatus::Running));
    assert!(running.pulse && running.tone == Tone::Success);
    assert!(look(Some(LaunchStatus::Ready)).pulse);
    // Starting and stopping are in between: a spinner, no glyph.
    for status in [LaunchStatus::Starting, LaunchStatus::Stopping] {
        let l = look(Some(status));
        assert!(l.icon.is_none() && l.tone == Tone::Warning && !l.pulse);
    }
    assert_eq!(look(Some(LaunchStatus::Failed)).tone, Tone::Destructive);
    assert_eq!(look(Some(LaunchStatus::TimedOut)).tone, Tone::Destructive);
    // A launch that never ran, and a finished one, stay quiet.
    assert_eq!(look(None).icon, Some(IconName::Circle));
    assert!(!look(Some(LaunchStatus::Completed)).pulse);
}
