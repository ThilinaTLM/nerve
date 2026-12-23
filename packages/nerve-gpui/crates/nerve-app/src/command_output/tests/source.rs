use std::cell::RefCell;

use futures::FutureExt;
use futures::executor::block_on;
use serde_json::{Value, json};

use super::*;

fn bash(status: &str) -> Value {
    json!({
        "id": "bash_1",
        "conversationId": "conv_1",
        "toolCallId": "tool_1",
        "command": "make",
        "workingDirectory": "/repo",
        "status": status,
        "processRef": null,
        "exitCode": null,
        "startedAt": "2026-01-01T00:00:00.000Z",
        "finishedAt": null,
    })
}

/// Serves byte ranges of a mutable file like `asyncBash.logs` (ASCII/UTF-8 text).
struct FileSource {
    text: RefCell<String>,
    status: RefCell<String>,
    requests: RefCell<Vec<Value>>,
}

impl FileSource {
    fn new(text: &str) -> Rc<Self> {
        Rc::new(Self {
            text: RefCell::new(text.to_string()),
            status: RefCell::new("running".to_string()),
            requests: Default::default(),
        })
    }

    fn source(self: &Rc<Self>, shared: Rc<RefCell<Option<AsyncBash>>>) -> AsyncBashLogSource {
        let file = self.clone();
        let fetch: Fetch = Rc::new(move |params| {
            let file = file.clone();
            async move {
                file.requests.borrow_mut().push(params.clone());
                let text = file.text.borrow();
                let total = text.len();
                let limit = params["limit"].as_u64().unwrap_or(PAGE_BYTES) as usize;
                let start = params["offset"]
                    .as_u64()
                    .map(|o| o as usize)
                    .unwrap_or(total.saturating_sub(limit))
                    .min(total);
                let end = (start + limit).min(total);
                Ok(json!({
                    "bash": bash(&file.status.borrow()),
                    "page": {
                        "text": &text[start..end],
                        "offset": start,
                        "nextOffset": end,
                        "totalBytes": total,
                    },
                }))
            }
            .boxed_local()
        });
        AsyncBashLogSource::new("conv_1", "bash_1", fetch, shared)
    }
}

fn setup(text: &str) -> (AsyncBashLogSource, Rc<FileSource>) {
    let file = FileSource::new(text);
    let source = file.source(Rc::new(RefCell::new(None)));
    (source, file)
}

fn texts(page: &LogPage) -> Vec<&str> {
    page.lines.iter().map(|l| l.text.as_str()).collect()
}

fn keys(page: &LogPage) -> Vec<&str> {
    page.lines.iter().map(|l| l.key.as_str()).collect()
}

#[test]
fn keys_lines_by_byte_offset_and_shows_the_unterminated_last_line() {
    let (source, _) = setup("one\ntwo\nthr");
    let tail = block_on(source.tail(500)).unwrap();
    assert_eq!(texts(&tail), ["one", "two", "thr"]);
    assert_eq!(keys(&tail), ["0", "4", "8"]);
    assert_eq!(tail.before, None);
    assert_eq!(tail.after, "8", "the partial line is read again");
}

#[test]
fn reads_a_growing_last_line_again_under_the_same_key() {
    let (source, file) = setup("one\ntw");
    let tail = block_on(source.tail(500)).unwrap();
    *file.text.borrow_mut() = "one\ntwo\nthree\n".into();
    let next = block_on(source.after(&tail.after, 500)).unwrap();
    assert_eq!(keys(&next.page), ["4", "8"]);
    assert_eq!(texts(&next.page), ["two", "three"]);
    assert_eq!(next.page.after, "14");
    assert!(!next.more);
}

#[test]
fn does_not_ask_for_more_while_the_last_line_is_unchanged() {
    let (source, _) = setup("one\npartial");
    let page = block_on(source.after("4", 500)).unwrap();
    assert_eq!(page.page.after, "4");
    assert!(!page.more);
}

#[test]
fn drops_a_partial_first_line_and_pages_back_to_complete_lines() {
    let line = |n: usize| format!("{n:09}\n");
    let count = (PAGE_BYTES as usize * 3 / 2).div_ceil(10);
    let text: String = (0..count).map(line).collect();
    let content = format!("x{text}");
    let (source, file) = setup(&content);

    let tail = block_on(source.tail(500)).unwrap();
    assert_eq!(tail.lines.len(), 500);
    assert_eq!(
        tail.lines.last().map(|l| l.text.as_str()),
        Some(line(count - 1).trim())
    );
    let before = tail.before.clone().unwrap();
    let first_key = tail.lines[0].key.clone();
    assert_eq!(before, first_key);

    let older = block_on(source.before(&before, 500)).unwrap();
    assert_eq!(
        older.lines.last().map(|l| l.key.as_str()),
        Some((before.parse::<u64>().unwrap() - 10).to_string().as_str())
    );
    assert_eq!(older.lines.len(), 500);
    assert_eq!(
        file.requests.borrow().last().unwrap(),
        &json!({
            "conversationId": "conv_1",
            "bashId": "bash_1",
            "offset": before.parse::<u64>().unwrap() - PAGE_BYTES,
            "limit": PAGE_BYTES,
        })
    );

    let start = block_on(source.before("11", 500)).unwrap();
    assert_eq!(texts(&start), [format!("x{}", line(0).trim())]);
    assert_eq!(start.before, None);
}

#[test]
fn splits_catch_up_reads_by_the_line_limit_and_continues() {
    let (source, _) = setup("a\nb\nc\nd\n");
    let first = block_on(source.after("0", 3)).unwrap();
    assert_eq!(texts(&first.page), ["a", "b", "c"]);
    assert_eq!(first.page.after, "6");
    assert!(first.more);
    let second = block_on(source.after(&first.page.after, 3)).unwrap();
    assert_eq!(texts(&second.page), ["d"]);
    assert!(!second.more);
}

#[test]
fn moves_past_a_full_page_without_a_newline() {
    let text = "y".repeat(PAGE_BYTES as usize + 10);
    let (source, _) = setup(&text);
    let page = block_on(source.after("0", 500)).unwrap();
    assert_eq!(page.page.lines.len(), 1);
    assert_eq!(page.page.after, PAGE_BYTES.to_string());
    assert!(page.more);
}

#[test]
fn shows_what_follows_the_last_carriage_return() {
    let (source, _) = setup("10%\r50%\r100%\r\ndone\r\n");
    let tail = block_on(source.tail(500)).unwrap();
    assert_eq!(texts(&tail), ["100%", "done"]);
}

#[test]
fn is_live_while_the_command_runs() {
    let file = FileSource::new("");
    *file.status.borrow_mut() = "running".into();
    let source = file.source(Rc::new(RefCell::new(None)));
    assert!(!source.live(), "unknown before the first response");
    block_on(source.tail(500)).unwrap();
    assert!(source.live());
    *file.status.borrow_mut() = "completed".into();
    block_on(source.after("0", 500)).unwrap();
    assert!(!source.live());
}

#[test]
fn invalid_cursor_or_reply_is_an_error_not_a_request() {
    let (source, file) = setup("hello");
    assert!(block_on(source.after("x", 5)).is_err());
    assert!(block_on(source.before("", 5)).is_err());
    assert!(file.requests.borrow().is_empty());
}

#[test]
fn multibyte_lines_keep_byte_offsets() {
    let (source, _) = setup("a😀éZ\nnext\n");
    let tail = block_on(source.tail(500)).unwrap();
    assert_eq!(texts(&tail), ["a😀éZ", "next"]);
    // "a" (1) + "😀" (4) + "é" (2) + "Z" (1) + "\n" (1) = 9 bytes.
    assert_eq!(keys(&tail), ["0", "9"]);
    assert_eq!(tail.after, "14");
}
