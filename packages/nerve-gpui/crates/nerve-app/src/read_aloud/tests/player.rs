use std::cell::RefCell;

use futures::channel::mpsc::UnboundedSender;
use gpui::TestAppContext;

use futures::channel::mpsc::unbounded;

use super::*;
use crate::notifications::LocalNotice;
use crate::settings::api::fake::{fake, hub};

type Replies = Rc<RefCell<Vec<UnboundedSender<Result<SpeechChunk, String>>>>>;

struct Harness {
    player: Entity<SpeechPlayer>,
    store: Entity<SettingsStore>,
    /// The texts requested, and where to answer them.
    texts: Rc<RefCell<Vec<Value>>>,
    replies: Replies,
    notices: Rc<RefCell<Vec<String>>>,
}

impl Harness {
    fn new(open: fn() -> Result<AudioOutput, String>, cx: &mut TestAppContext) -> Self {
        let hub = hub(cx);
        let api = fake();
        let store = cx.new(|cx| SettingsStore::new(hub.clone(), api, cx));
        cx.run_until_parked();
        let (texts, replies) = (Rc::<RefCell<Vec<Value>>>::default(), Replies::default());
        let backend = Backend {
            speak: Rc::new({
                let (texts, replies) = (texts.clone(), replies.clone());
                move |request| {
                    let (tx, rx) = unbounded();
                    texts
                        .borrow_mut()
                        .push(serde_json::to_value(request).unwrap());
                    replies.borrow_mut().push(tx);
                    rx
                }
            }),
            open,
        };
        let notices = Rc::<RefCell<Vec<String>>>::default();
        cx.update(|cx| {
            let notices = notices.clone();
            cx.subscribe(&hub, move |_, notice: &LocalNotice, _| {
                notices
                    .borrow_mut()
                    .push(format!("{}: {}", notice.title, notice.detail))
            })
            .detach();
        });
        let player = cx.new({
            let store = store.clone();
            |cx| SpeechPlayer::with_backend(hub, store, backend, cx)
        });
        let this = Self {
            player,
            store,
            texts,
            replies,
            notices,
        };
        this.set(
            json!({ "enabled": true, "engine": { "kind": "local", "pack": "p" }, "voice": "a", "speed": 1.0 }),
            cx,
        );
        this
    }

    fn set(&self, speech: Value, cx: &mut TestAppContext) {
        self.store.update(cx, |store, cx| {
            store.replace_draft(json!({ "speech": speech }), cx)
        });
        cx.run_until_parked();
    }

    fn read(&self, source: Source, text: &str, cx: &mut TestAppContext) {
        let content = Content::Markdown {
            text: text.into(),
            start: Start::Block(0),
        };
        self.player
            .update(cx, |player, cx| player.read(source, content, cx));
        cx.run_until_parked();
    }

    fn answer(&self, ix: usize, range: Range<usize>, cx: &mut TestAppContext) {
        self.replies.borrow()[ix]
            .unbounded_send(Ok(SpeechChunk {
                sample_rate: 24_000,
                range: Some(range),
                samples: vec![0; 24_000 * 60],
            }))
            .unwrap();
        cx.run_until_parked();
    }

    fn state(&self, source: &Source, cx: &mut TestAppContext) -> Option<ReadingState> {
        self.player.read_with(cx, |player, _| player.state(source))
    }
}

fn silent() -> Result<AudioOutput, String> {
    Ok(AudioOutput::silent())
}

fn message(id: &str) -> Source {
    Source::Message {
        conversation_id: "c".into(),
        row: RowKey::Event {
            event_id: id.into(),
            index: 0,
        },
    }
}

#[gpui::test]
fn plays_pauses_and_highlights_the_source_sentence(cx: &mut TestAppContext) {
    let h = Harness::new(silent, cx);
    let source = message("a");
    let text = "😀 It is **5 ms**. Then more.";
    h.read(source.clone(), text, cx);
    let state = h.state(&source, cx).unwrap();
    assert_eq!(state.phase, Phase::Preparing);
    let spoken = "It is 5 milliseconds.";
    assert_eq!(
        h.texts.borrow()[0],
        json!({ "text": format!("{spoken} Then more."), "voice": "a", "speed": 1.0 })
    );
    h.answer(0, 0..spoken.len(), cx);
    assert_eq!(h.state(&source, cx).unwrap().phase, Phase::Playing);
    let highlight = h.player.read_with(cx, |p, _| p.highlight(&source)).unwrap();
    assert_eq!(&text[highlight], "😀 It is **5 ms**.");
    h.player.update(cx, |p, cx| p.set_paused(true, cx));
    assert!(h.state(&source, cx).unwrap().paused);
}

#[gpui::test]
fn another_reading_ends_the_first(cx: &mut TestAppContext) {
    let h = Harness::new(silent, cx);
    h.read(message("a"), "One.", cx);
    h.read(message("b"), "Two.", cx);
    assert!(h.state(&message("a"), cx).is_none());
    assert!(h.state(&message("b"), cx).is_some());
    assert!(
        h.replies.borrow()[0].is_closed(),
        "the first request is dropped"
    );
    h.player.update(cx, |p, cx| p.leave_conversation("c", cx));
    cx.run_until_parked();
    assert!(h.replies.borrow()[1].is_closed());
    assert!(h.notices.borrow().is_empty());
}

#[gpui::test]
fn a_new_voice_restarts_the_block_and_off_stops(cx: &mut TestAppContext) {
    let h = Harness::new(silent, cx);
    h.read(message("a"), "One.\n\nTwo.", cx);
    h.answer(0, 5..9, cx);
    let engine = json!({ "kind": "local", "pack": "p" });
    h.set(
        json!({ "enabled": true, "engine": engine, "voice": "b", "speed": 1.0 }),
        cx,
    );
    assert_eq!(
        h.texts.borrow()[1],
        json!({ "text": "Two.", "voice": "b", "speed": 1.0 })
    );
    h.set(json!({ "enabled": false, "engine": engine }), cx);
    assert!(h.state(&message("a"), cx).is_none());
}

#[gpui::test]
fn reading_before_it_is_set_up_opens_its_settings(cx: &mut TestAppContext) {
    let h = Harness::new(silent, cx);
    let engine = json!({ "kind": "local", "pack": "p" });
    for speech in [
        json!({ "enabled": false, "engine": engine }),
        json!({ "enabled": true, "engine": null }),
    ] {
        h.set(speech, cx);
        h.read(message("a"), "One.", cx);
        assert!(h.state(&message("a"), cx).is_none());
    }
    assert!(h.texts.borrow().is_empty());
    let hub = h.player.read_with(cx, |p, _| p.hub.clone());
    let page = hub.read_with(cx, |hub, cx| {
        let tabs = hub.tabs(cx);
        let tab = tabs.settings(tabs.active()?.id())?;
        Some(tab.page.clone())
    });
    assert_eq!(page.as_deref(), Some("read-aloud"));
}

#[gpui::test]
fn failures_are_reported(cx: &mut TestAppContext) {
    let h = Harness::new(silent, cx);
    h.read(message("a"), "One.", cx);
    h.replies.borrow()[0]
        .unbounded_send(Err("Busy.".into()))
        .unwrap();
    cx.run_until_parked();
    h.read(message("a"), "---", cx);
    let deaf = Harness::new(|| Err("none".into()), cx);
    deaf.read(message("a"), "One.", cx);
    assert!(deaf.state(&message("a"), cx).is_none());
    assert_eq!(
        *h.notices.borrow(),
        ["Could not read aloud: Busy.", "Nothing to read aloud: "]
    );
    assert_eq!(
        *deaf.notices.borrow(),
        [format!("Could not read aloud: {NO_DEVICE}")]
    );
}
