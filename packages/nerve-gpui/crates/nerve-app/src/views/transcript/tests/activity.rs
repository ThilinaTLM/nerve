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

#[gpui::test]
fn a_pending_command_opens_its_output(cx: &mut gpui::TestAppContext) {
    use super::super::messages::MessageHost;
    let sent = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let log = sent.clone();
    cx.update(|cx| {
        cx.set_global(nerve_ui::Theme::new(nerve_ui::ThemeId::NerveDark));
        cx.set_global(MessageHost::new(move |intent, _, _| {
            log.borrow_mut().push(intent)
        }));
    });
    let view = RunActivityView {
        kind: RunActivityKind::Waiting,
        retry: None,
        elapsed: None,
        pending: vec![PendingWork {
            kind: PendingKind::Command,
            id: "bash_1".into(),
            label: "gh pr checks 756 --watch".into(),
            title: "gh pr checks 756 --watch".into(),
            model: None,
            since_ms: None,
        }],
        ..active()
    };
    let (_, cx) = cx.add_window_view(|_, cx| ActivityRow::new("activity:test".into(), view, cx));
    cx.update(|window, cx| window.focus_next(cx));
    cx.simulate_keystrokes("enter");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
    });
    assert!(matches!(
        sent.borrow().as_slice(),
        [MessageIntent::OpenTask(id)] if id == "bash_1"
    ));
}

#[test]
fn chips_that_do_not_fit_leave_room_for_the_count() {
    let widths = [px(100.), px(100.), px(100.)];
    let fit = |room: f32| fitting(&widths, px(4.), px(room), px(40.));
    assert_eq!(fit(312.), 3);
    // Two chips take 208, but not with the count beside them.
    assert_eq!(fit(311.), 2);
    assert_eq!(fit(240.), 1);
    assert_eq!(fit(20.), 1);
}
