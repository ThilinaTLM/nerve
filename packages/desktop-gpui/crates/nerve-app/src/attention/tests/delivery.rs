use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use futures::channel::mpsc::unbounded;
use gpui::{AppContext as _, TestAppContext};
use nerve_client::DaemonTarget;
use nerve_ui::theme::{Theme, ThemeId};

use super::*;

/// The alerts of a test build until a test records them.
pub struct Silent;

impl Alerts for Silent {
    fn show(&mut self, _: Notification, _: &mut App) {}
    fn withdraw(&mut self, _: &str, _: &mut App) {}
    fn play(&mut self, _: &str) {}
    fn count(&mut self, _: u32, _: &mut App) {}
    fn close(&mut self) {}
}

type Log = Rc<RefCell<Vec<String>>>;

struct Recorder(Log);

impl Alerts for Recorder {
    fn show(&mut self, n: Notification, _: &mut App) {
        self.0
            .borrow_mut()
            .push(format!("show {} {}", n.tag, n.title));
    }

    fn withdraw(&mut self, tag: &str, _: &mut App) {
        self.0.borrow_mut().push(format!("withdraw {tag}"));
    }

    fn play(&mut self, tone: &str) {
        self.0.borrow_mut().push(format!("play {tone}"));
    }

    fn count(&mut self, count: u32, _: &mut App) {
        self.0.borrow_mut().push(format!("count {count}"));
    }

    fn close(&mut self) {}
}

fn delivery(cx: &mut TestAppContext) -> (Entity<Delivery>, Log) {
    let (_, conversations) = unbounded();
    let (_, workbench) = unbounded();
    let hub = cx.update(|cx| {
        cx.set_global(Theme::new(ThemeId::NerveDark));
        cx.new(|cx| {
            Hub::with_channels(
                DaemonTarget::new(PathBuf::from("/nonexistent")),
                None,
                (Client::offline(), conversations),
                (Client::offline(), workbench),
                cx,
            )
        })
    });
    let delivery = hub.read_with(cx, |hub, _| hub.delivery.clone());
    let log = Log::default();
    delivery.update(cx, |d, _| d.alerts = Box::new(Recorder(log.clone())));
    (delivery, log)
}

fn summary(id: &str, status: &str, pending: Option<(&str, &str, &str)>) -> ConversationSummary {
    let pending = pending.map(|(conversation, call, kind)| {
        json!({
            "conversationId": conversation, "conversationTitle": "Researcher",
            "toolCallId": call, "kind": kind,
        })
    });
    serde_json::from_value(json!({
        "id": id, "projectId": "p1", "title": "Fix bug", "status": status,
        "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:00:00.000Z",
        "childCount": 0, "paused": false, "pendingWork": false, "references": [],
        "pendingInput": pending, "completedAt": null, "pinnedAt": null,
        "statusClearedAt": null, "lastUserMessageAt": null, "lastParentPromptAt": null,
        "parentConversationId": null, "parentToolCallId": null,
    }))
    .expect("summary")
}

/// Observes `row` and lets the coalesced sound play.
fn observe(
    delivery: &Entity<Delivery>,
    row: ConversationSummary,
    viewing: bool,
    cx: &mut TestAppContext,
) {
    delivery.update(cx, |d, cx| d.observe(&row, viewing, Some("Atlas"), cx));
    cx.executor().advance_clock(SOUND_COALESCE);
}

fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.borrow_mut())
}

const APPROVAL: Option<(&str, &str, &str)> = Some(("root", "t1", "approval"));

#[gpui::test]
fn an_approval_while_away_notifies_once_and_is_withdrawn_when_answered(cx: &mut TestAppContext) {
    let (delivery, log) = delivery(cx);
    observe(&delivery, summary("root", "running", None), false, cx);
    observe(&delivery, summary("root", "waiting", APPROVAL), true, cx);
    observe(&delivery, summary("root", "waiting", APPROVAL), true, cx);
    assert_eq!(take(&log), ["show root Approval needed", "play bell"]);
    observe(&delivery, summary("root", "running", None), true, cx);
    assert_eq!(take(&log), ["withdraw root"]);
}

#[gpui::test]
fn in_view_is_silent_elsewhere_sounds_and_idle_is_away(cx: &mut TestAppContext) {
    let (delivery, log) = delivery(cx);
    delivery.update(cx, |d, cx| d.set_focused(true, cx));
    observe(&delivery, summary("root", "running", None), true, cx);
    observe(&delivery, summary("root", "waiting", APPROVAL), true, cx);
    assert!(take(&log).is_empty());

    observe(&delivery, summary("other", "running", None), false, cx);
    observe(&delivery, summary("other", "idle", None), false, cx);
    assert_eq!(take(&log), ["play success"]);

    cx.executor().advance_clock(PRESENCE_IDLE);
    observe(&delivery, summary("root", "failed", None), true, cx);
    assert_eq!(take(&log), ["show root Agent failed", "play alert"]);
}

#[gpui::test]
fn coinciding_events_share_the_most_urgent_sound(cx: &mut TestAppContext) {
    let (delivery, log) = delivery(cx);
    delivery.update(cx, |d, cx| {
        d.observe(&summary("a", "running", None), false, None, cx);
        d.observe(&summary("b", "running", None), false, None, cx);
        d.observe(&summary("a", "idle", None), false, None, cx);
        let question = Some(("child", "t2", "user_input"));
        d.observe(&summary("b", "running", question), false, None, cx);
    });
    cx.executor().advance_clock(SOUND_COALESCE);
    assert_eq!(
        take(&log),
        [
            "show a Agent finished",
            "show b Researcher · question for you",
            "play bell"
        ]
    );
    // Nothing more within the throttle's interval.
    observe(&delivery, summary("a", "failed", None), false, cx);
    assert_eq!(take(&log), ["show a Agent failed"]);
}

#[gpui::test]
fn mute_stop_and_a_new_baseline_alert_nothing(cx: &mut TestAppContext) {
    let (delivery, log) = delivery(cx);
    observe(&delivery, summary("root", "running", None), false, cx);
    delivery.update(cx, |d, cx| d.set_muted(true, cx));
    observe(&delivery, summary("root", "waiting", APPROVAL), false, cx);
    delivery.update(cx, |d, cx| d.send_test(cx));
    assert!(take(&log).is_empty());
    delivery.update(cx, |d, cx| d.set_muted(false, cx));

    observe(&delivery, summary("root", "running", None), false, cx);
    delivery.update(cx, |d, cx| d.note_stop("root", cx));
    observe(&delivery, summary("root", "idle", None), false, cx);
    assert!(take(&log).is_empty());

    observe(&delivery, summary("root", "running", None), false, cx);
    delivery.update(cx, |d, cx| d.reset(cx));
    observe(&delivery, summary("root", "interrupted", None), false, cx);
    assert!(take(&log).is_empty());
}

#[gpui::test]
fn a_click_opens_the_sub_agent_that_asked(cx: &mut TestAppContext) {
    let (delivery, log) = delivery(cx);
    let clicked = Rc::new(RefCell::new(Vec::new()));
    let seen = clicked.clone();
    cx.update(|cx| {
        cx.subscribe(&delivery, move |_, event: &Clicked, _| {
            seen.borrow_mut().push(event.open.clone())
        })
        .detach();
    });
    observe(&delivery, summary("root", "running", None), false, cx);
    let question = Some(("child", "t1", "user_input"));
    observe(&delivery, summary("root", "running", question), false, cx);
    delivery.update(cx, |d, cx| d.respond(Response::Clicked("root".into()), cx));
    assert_eq!(
        *clicked.borrow(),
        [Some(("root".to_string(), "child".to_string()))]
    );
    take(&log);
}

#[gpui::test]
fn a_failed_stop_does_not_silence_the_result(cx: &mut TestAppContext) {
    let (delivery, log) = delivery(cx);
    observe(&delivery, summary("root", "running", None), false, cx);
    delivery.update(cx, |d, cx| {
        d.note_stop("root", cx);
        d.stop_failed("root");
    });
    observe(&delivery, summary("root", "idle", None), false, cx);
    assert_eq!(take(&log), ["show root Agent finished", "play success"]);
}

#[gpui::test]
fn the_app_icon_counts_waiting_conversations_while_they_are_known(cx: &mut TestAppContext) {
    let (delivery, log) = delivery(cx);
    let index = delivery.read_with(cx, |d, _| d.index.clone());
    let project = serde_json::from_value(json!({
        "id": "p1", "name": "Atlas", "directory": "/atlas",
        "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:00:00.000Z",
    }))
    .expect("project");
    index.update(cx, |index, cx| index.insert_project(project, cx));
    let list = index.update(cx, |index, cx| index.list_or_insert("p1", cx));
    let rows = vec![
        summary("a", "waiting", APPROVAL),
        summary("b", "waiting", APPROVAL),
        summary("c", "idle", None),
    ];
    list.update(cx, |list, cx| list.set(rows, cx));
    // Not every project is listed yet.
    assert!(take(&log).is_empty());
    delivery.update(cx, |d, cx| d.listed(cx));
    assert_eq!(take(&log), ["count 2"]);
    list.update(cx, |list, cx| list.remove("a", cx));
    assert_eq!(take(&log), ["count 1"]);
    delivery.update(cx, |d, cx| d.reset(cx));
    assert_eq!(take(&log), ["count 0"]);
}
