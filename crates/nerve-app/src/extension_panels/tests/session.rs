use super::*;
use serde_json::json;

fn values(request: Option<Request>) -> Value {
    match request {
        Some(Request::Event { values, .. }) => Value::Object(values),
        other => panic!("{other:?}"),
    }
}

#[test]
fn typing_during_a_request_is_kept_and_sent_after_it() {
    let mut session = Session::default();
    session.change("0/0", "text", json!("a"));
    assert_eq!(values(session.next()), json!({ "text": "a" }));
    session.change("0/0", "text", json!("ab"));
    assert_eq!(session.next(), None);
    assert_eq!(session.local("text"), Some(&json!("ab")));
    session.answered(Some(5));
    // The answer knows only "a"; the field still shows "ab".
    assert_eq!(session.local("text"), Some(&json!("ab")));
    assert_eq!(values(session.next()), json!({ "text": "ab" }));
    session.answered(Some(6));
    assert_eq!(session.local("text"), None);
    assert_eq!(session.next(), None);
}

#[test]
fn a_click_carries_the_changes_before_it() {
    let mut session = Session::default();
    session.change("0/0", "text", json!("a"));
    session.event("0/1", PanelEventKind::Click);
    let Some(Request::Event { key, event, values }) = session.next() else {
        panic!()
    };
    assert_eq!((key.as_str(), event), ("0/1", PanelEventKind::Click));
    assert_eq!(Value::Object(values), json!({ "text": "a" }));
    session.answered(Some(1));
    assert_eq!(session.next(), None);
}

#[test]
fn only_news_is_read_again() {
    let mut session = Session::default();
    session.refresh();
    assert_eq!(session.next(), Some(Request::Get));
    // Arrives while the answer is on its way, which already has it.
    session.answered(Some(7));
    session.noticed(7);
    assert_eq!(session.next(), None);
    session.noticed(8);
    assert_eq!(session.next(), Some(Request::Get));
}

#[test]
fn a_failed_event_keeps_the_fields() {
    let mut session = Session::default();
    session.change("0/0", "text", json!("a"));
    session.event("0/1", PanelEventKind::Click);
    session.next();
    session.answered(None);
    assert_eq!(session.local("text"), Some(&json!("a")));
    assert_eq!(session.next(), None);
    session.event("0/1", PanelEventKind::Click);
    assert_eq!(values(session.next()), json!({ "text": "a" }));
}
