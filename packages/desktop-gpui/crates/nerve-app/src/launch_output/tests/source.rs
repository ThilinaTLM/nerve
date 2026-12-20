use std::cell::RefCell;

use futures::executor::block_on;

use super::*;

fn event(seq: u64, stream: &str, level: &str) -> Value {
    json!({
        "seq": seq, "ts": "2026-01-01T00:00:01.000Z", "stream": stream,
        "level": level, "line": format!("line {seq}"),
    })
}

fn response(events: Vec<Value>, page: Value) -> Value {
    let next = events.last().and_then(|e| e["seq"].as_u64()).unwrap_or(0);
    let mut value = json!({
        "launch": {}, "events": events, "nextCursor": next,
        "hasMoreBefore": false, "hasMoreAfter": false, "mode": "recent",
    });
    for (key, field) in page.as_object().into_iter().flatten() {
        value[key] = field.clone();
    }
    value
}

type Sent = Rc<RefCell<Vec<Value>>>;

fn setup(reply: Value) -> (LaunchLogSource, Sent, Rc<Cell<bool>>) {
    let sent: Sent = Default::default();
    let live = Rc::new(Cell::new(true));
    let log = sent.clone();
    let fetch: Fetch = Rc::new(move |params| {
        log.borrow_mut().push(params);
        let reply = reply.clone();
        async move { Ok(reply) }.boxed_local()
    });
    (
        LaunchLogSource::new("launch_1", fetch, live.clone()),
        sent,
        live,
    )
}

#[test]
fn maps_events_to_lines_keyed_by_sequence() {
    let (source, sent, _) = setup(response(
        vec![
            event(7, "stdout", "info"),
            event(8, "stderr", "error"),
            event(9, "stdout", "warn"),
        ],
        json!({ "hasMoreBefore": true }),
    ));
    let page = block_on(source.tail(500)).unwrap();
    assert_eq!(
        sent.borrow()[0],
        json!({ "launchId": "launch_1", "mode": "recent", "limit": 500 })
    );
    let line = &page.lines[1];
    assert_eq!(line.key, "8");
    assert_eq!(line.text, "line 8");
    assert_eq!(line.ts.as_deref(), Some("2026-01-01T00:00:01.000Z"));
    assert_eq!(line.stream, Some(LogStream::Stderr));
    assert_eq!(line.level, Some(LogLevel::Error));
    assert_eq!(page.lines[2].level, Some(LogLevel::Warn));
    assert_eq!(page.before.as_deref(), Some("7"));
    assert_eq!(page.after, "9");
    assert!(!page.truncated);
}

#[test]
fn pages_with_sequence_cursors_and_reports_newer_events() {
    let (source, sent, _) = setup(response(
        vec![event(11, "stdout", "info"), event(12, "stdout", "info")],
        json!({ "hasMoreAfter": true, "truncated": true }),
    ));
    let older = block_on(source.before("11", 2)).unwrap();
    assert_eq!(older.before, None, "no older events");
    assert!(older.truncated);
    let newer = block_on(source.after("10", 2)).unwrap();
    assert!(newer.more);
    assert_eq!(newer.page.after, "12");
    assert_eq!(
        *sent.borrow(),
        [
            json!({ "launchId": "launch_1", "mode": "recent", "beforeSeq": 11, "limit": 2 }),
            json!({ "launchId": "launch_1", "mode": "since_cursor", "sinceSeq": 10, "limit": 2 }),
        ]
    );
}

#[test]
fn a_bad_cursor_or_reply_is_an_error_not_a_request() {
    let (source, sent, _) = setup(json!({ "events": "nope" }));
    assert!(block_on(source.after("x", 5)).is_err());
    assert!(block_on(source.before("", 5)).is_err());
    assert!(sent.borrow().is_empty());
    assert!(block_on(source.tail(5)).is_err());
}

#[test]
fn is_live_as_long_as_the_owner_says_and_pushes() {
    let (source, _, live) = setup(response(vec![], json!({})));
    assert!(source.live());
    live.set(false);
    assert!(!source.live());
    assert!(source.pushed());
}
