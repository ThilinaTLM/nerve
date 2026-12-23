//! The app's speech player (the web's `speech-player.svelte.ts`): one reading
//! at a time. A reading is split into pieces, one synthesize request each and
//! one piece ahead of playback, whose sentences go into a single audio feed,
//! so there is no gap between pieces.

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::Duration;

use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use futures::{FutureExt as _, StreamExt as _, select_biased};
use gpui::{AppContext as _, AsyncApp, Context, Entity, EntityId, Subscription, Task, WeakEntity};
use nerve_client::contracts::SpeechSynthesizeRequest;
use nerve_client::{DaemonTarget, SpeechChunk};
use serde_json::{Value, json};

use super::pieces::{self, Piece, Start, skip_target};
use super::speakable::Reading;
use super::timeline::{Spoken, Timeline};
use crate::audio::{AudioOutput, unbounded_mono};
use crate::hub::Hub;
use crate::markdown::MarkdownDoc;
use crate::notifications::Level;
use crate::settings::store::{SettingsStore, settings_store};
use crate::settings_target::SettingsTarget;
use crate::transcript::rows::RowKey;

/// How often the audio clock is compared with the sentences.
const TICK: Duration = Duration::from_millis(40);

const NO_DEVICE: &str = "No audio output device was found.";

/// What is being read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Message {
        conversation_id: String,
        row: RowKey,
    },
    /// A Markdown preview, by its view.
    Document(EntityId),
    /// The voice preview of Settings.
    VoicePreview,
}

/// The text of a reading.
pub enum Content {
    /// A whole Markdown source, read from `start` on. What is read is
    /// highlighted in it.
    Markdown { text: String, start: Start },
    /// A part of one, which is not highlighted.
    Selection(String),
    /// Text that is already speakable.
    Plain(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Audio is on its way.
    Preparing,
    Playing,
}

/// What the controls of a reading show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadingState {
    pub phase: Phase,
    pub paused: bool,
    /// It has paragraphs to skip between.
    pub can_skip: bool,
}

type Chunks = UnboundedReceiver<Result<SpeechChunk, String>>;

/// Where speech comes from and goes to; tests replace it.
#[derive(Clone)]
struct Backend {
    speak: Rc<dyn Fn(SpeechSynthesizeRequest) -> Chunks>,
    open: fn() -> Result<AudioOutput, String>,
}

/// Runs a request on its own thread: it blocks for as long as the text takes
/// to synthesize. Dropping the receiver ends it at the next sentence.
fn speak(target: DaemonTarget, request: SpeechSynthesizeRequest) -> Chunks {
    let (tx, rx) = unbounded();
    std::thread::spawn(move || {
        let result = nerve_client::synthesize(&target, &request, |chunk| {
            match tx.unbounded_send(Ok(chunk)) {
                Ok(()) => std::ops::ControlFlow::Continue(()),
                Err(_) => std::ops::ControlFlow::Break(()),
            }
        });
        if let Err(e) = result {
            let _ = tx.unbounded_send(Err(format!("{e:#}")));
        }
    });
    rx
}

/// The settings a reading depends on.
#[derive(Clone, Debug, Default, PartialEq)]
struct Preferences {
    /// Switched on and a model chosen.
    ready: bool,
    highlight: bool,
    voice: Option<String>,
    speed: Option<f64>,
}

impl Preferences {
    fn of(settings: Option<&Value>) -> Self {
        let Some(speech) = settings.map(|s| &s["speech"]) else {
            return Self::default();
        };
        Self {
            ready: speech["enabled"] == true && speech["engine"].is_object(),
            highlight: speech["highlight"] != false,
            voice: speech["voice"].as_str().map(str::to_string),
            speed: speech["speed"].as_f64(),
        }
    }
}

/// The sentence being read.
#[derive(Clone, Debug, PartialEq)]
struct ReadPoint {
    block: usize,
    /// Bytes of the Markdown source.
    source: Range<usize>,
}

struct Session {
    source: Source,
    phase: Phase,
    paused: bool,
    /// Set once the text is prepared.
    reading: Option<Arc<Reading>>,
    pieces: Vec<Piece>,
    timeline: Timeline,
    output: Option<AudioOutput>,
    /// The open end of the audio; dropped once every piece is in.
    feed: Option<Sender<Vec<f32>>>,
    point: Option<ReadPoint>,
    /// Where it was asked to start.
    start: Start,
    /// The block being read (or about to be) and when it started.
    block: usize,
    block_since: f64,
    _task: Task<()>,
}

impl Session {
    fn position(&self) -> f64 {
        match (&self.output, self.phase) {
            (Some(output), Phase::Playing) => output.position(),
            _ => 0.,
        }
    }
}

pub struct SpeechPlayer {
    hub: Entity<Hub>,
    store: Entity<SettingsStore>,
    backend: Backend,
    preferences: Preferences,
    session: Option<Session>,
    _subscription: Subscription,
}

impl SpeechPlayer {
    pub fn new(hub: Entity<Hub>, cx: &mut Context<Self>) -> Self {
        let store = settings_store(&hub, cx);
        let target = hub.read(cx).daemon.clone();
        let backend = Backend {
            speak: Rc::new(move |request| speak(target.clone(), request)),
            open: AudioOutput::open_device,
        };
        Self::with_backend(hub, store, backend, cx)
    }

    fn with_backend(
        hub: Entity<Hub>,
        store: Entity<SettingsStore>,
        backend: Backend,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscription = cx.observe(&store, |this, _, cx| this.settings_changed(cx));
        let preferences = Preferences::of(store.read(cx).draft());
        Self {
            hub,
            store,
            backend,
            preferences,
            session: None,
            _subscription: subscription,
        }
    }

    pub fn state(&self, source: &Source) -> Option<ReadingState> {
        let session = self.session.as_ref().filter(|s| s.source == *source)?;
        Some(ReadingState {
            phase: session.phase,
            paused: session.paused,
            can_skip: session
                .reading
                .as_ref()
                .is_some_and(|r| !r.segments.is_empty()),
        })
    }

    pub fn source(&self) -> Option<&Source> {
        self.session.as_ref().map(|s| &s.source)
    }

    /// The part of `source`'s Markdown being read, unless highlighting is
    /// off.
    pub fn highlight(&self, source: &Source) -> Option<Range<usize>> {
        self.read_point(source)
            .filter(|_| self.preferences.highlight)
    }

    /// The part being read, for following it.
    pub fn read_point(&self, source: &Source) -> Option<Range<usize>> {
        let session = self.session.as_ref().filter(|s| s.source == *source)?;
        Some(session.point.as_ref()?.source.clone())
    }

    /// Starts a reading; the current one stops. Before read aloud is set up,
    /// it opens the page that does that instead.
    pub fn read(&mut self, source: Source, content: Content, cx: &mut Context<Self>) {
        if !self.preferences.ready {
            return self.hub.update(cx, |hub, cx| {
                hub.open_settings(SettingsTarget::page("read-aloud"), cx)
            });
        }
        let (text, start, whole) = match content {
            Content::Markdown { text, start } => (text, start, true),
            Content::Selection(text) => (text, Start::Block(0), false),
            Content::Plain(text) => {
                return self.launch(
                    source,
                    Prepared::Ready(Arc::new(Reading::plain(text))),
                    Start::Block(0),
                    cx,
                );
            }
        };
        let prepare = cx.background_spawn(async move {
            let doc = MarkdownDoc::new(&text, false);
            let reading = Reading::of(doc.blocks());
            Arc::new(if whole {
                reading
            } else {
                Reading::plain(reading.text)
            })
        });
        self.launch(source, Prepared::Pending(prepare), start, cx);
    }

    /// Pauses or resumes at the same spot.
    pub fn set_paused(&mut self, paused: bool, cx: &mut Context<Self>) {
        if let Some(session) = &mut self.session
            && session.paused != paused
        {
            session.paused = paused;
            if let Some(output) = &mut session.output {
                output.set_paused(paused);
            }
            cx.notify();
        }
    }

    /// Goes to the next or the previous paragraph.
    pub fn skip(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(session) = &self.session else { return };
        let Some(reading) = &session.reading else {
            return;
        };
        let elapsed = session.position() - session.block_since;
        if let Some(target) = skip_target(reading, session.block, forward, elapsed) {
            self.restart(Start::Block(target), cx);
        }
    }

    /// Stops the reading and releases the audio device.
    pub fn stop(&mut self, cx: &mut Context<Self>) {
        if self.session.take().is_some() {
            cx.notify();
        }
    }

    /// Stops the reading of `source`, if it is the current one. Returns
    /// whether it was.
    pub fn stop_reading(&mut self, source: &Source, cx: &mut Context<Self>) -> bool {
        let current = self.source() == Some(source);
        if current {
            self.stop(cx);
        }
        current
    }

    /// Stops a reading in a conversation that is no longer shown.
    pub fn leave_conversation(&mut self, id: &str, cx: &mut Context<Self>) {
        if matches!(self.source(), Some(Source::Message { conversation_id, .. }) if conversation_id == id)
        {
            self.stop(cx);
        }
    }

    fn settings_changed(&mut self, cx: &mut Context<Self>) {
        let next = Preferences::of(self.store.read(cx).draft());
        if next == self.preferences {
            return;
        }
        let voice_changed =
            next.voice != self.preferences.voice || next.speed != self.preferences.speed;
        self.preferences = next;
        if !self.preferences.ready {
            self.session = None;
        } else if voice_changed && let Some(session) = &self.session {
            // The same sentence again: its block may be a long list.
            let start = session
                .point
                .as_ref()
                .map_or(session.start, |point| Start::Source(point.source.start));
            self.restart(start, cx);
        }
        cx.notify();
    }

    /// Reads on from `start`, with the current voice and speed.
    fn restart(&mut self, start: Start, cx: &mut Context<Self>) {
        // While the text is still being prepared nothing was requested yet.
        let Some(session) = &self.session else { return };
        let Some(reading) = session.reading.clone() else {
            return;
        };
        let (source, paused) = (session.source.clone(), session.paused);
        self.launch(source, Prepared::Ready(reading), start, cx);
        if let Some(session) = &mut self.session {
            session.paused = paused;
        }
    }

    fn launch(&mut self, source: Source, prepared: Prepared, start: Start, cx: &mut Context<Self>) {
        // Releases the device and ends the requests of the old reading.
        self.session = None;
        let reading = match &prepared {
            Prepared::Ready(reading) => Some(reading.clone()),
            Prepared::Pending(_) => None,
        };
        let task = cx.spawn(async move |this, cx| {
            let result = run(&this, prepared, start, cx).await;
            let _ = this.update(cx, |this, cx| this.finish(result, cx));
        });
        self.session = Some(Session {
            source,
            phase: Phase::Preparing,
            paused: false,
            reading,
            pieces: Vec::new(),
            timeline: Timeline::default(),
            output: None,
            feed: None,
            point: None,
            start,
            block: 0,
            block_since: 0.,
            _task: task,
        });
        cx.notify();
    }

    fn finish(&mut self, result: Result<(), Stop>, cx: &mut Context<Self>) {
        self.stop(cx);
        let (level, title, detail) = match result {
            Ok(()) => return,
            Err(Stop::Empty) => (Level::Info, "Nothing to read aloud", String::new()),
            Err(Stop::Failed(message)) => (Level::Error, "Could not read aloud", message),
        };
        self.hub
            .update(cx, |hub, cx| hub.notify(level, title, detail, cx));
    }

    fn request(&self, piece: usize) -> Option<Chunks> {
        let text = &self.session.as_ref()?.pieces.get(piece)?.text;
        let mut request = json!({ "text": text });
        if let Some(voice) = &self.preferences.voice {
            request["voice"] = json!(voice);
        }
        if let Some(speed) = self.preferences.speed {
            request["speed"] = json!(speed);
        }
        let request = serde_json::from_value(request)
            .map_err(|e| log::error!("speech request: {e}"))
            .ok()?;
        Some((self.backend.speak)(request))
    }

    /// Queues a sentence behind the audio so far; the first starts playing.
    fn queue(&mut self, piece: usize, chunk: SpeechChunk, cx: &mut Context<Self>) {
        let Some(session) = &mut self.session else {
            return;
        };
        let Some(output) = &mut session.output else {
            return;
        };
        let feed = session.feed.get_or_insert_with(|| {
            let (tx, feed) = unbounded_mono(chunk.sample_rate);
            output.start(feed, 0., session.paused);
            tx
        });
        let seconds = chunk.samples.len() as f64 / f64::from(chunk.sample_rate);
        let samples = chunk.samples.iter().map(|s| f32::from(*s) / 32768.);
        let _ = feed.send(samples.collect());
        session.timeline.push(
            seconds,
            Spoken {
                piece,
                range: chunk.range,
            },
        );
        if session.phase != Phase::Playing {
            session.phase = Phase::Playing;
            cx.notify();
        }
    }

    /// Moves the read point to the sentence that is audible now.
    fn tick(&mut self, cx: &mut Context<Self>) {
        let Some(session) = &mut self.session else {
            return;
        };
        let position = session.position();
        let Some(Spoken {
            piece,
            range: Some(range),
        }) = session.timeline.at(position)
        else {
            return;
        };
        let mut heard = session.pieces[*piece]
            .segments
            .iter()
            .filter(|s| s.range.start < range.end && s.range.end > range.start);
        let Some(first) = heard.next() else { return };
        let block = first.block;
        let source = heard
            .filter(|s| s.block == block)
            .fold(first.source.clone(), |all, s| {
                all.start.min(s.source.start)..all.end.max(s.source.end)
            });
        let point = Some(ReadPoint { block, source });
        if session.point != point {
            if session.block != block {
                session.block = block;
                session.block_since = position;
            }
            session.point = point;
            cx.notify();
        }
    }
}

enum Prepared {
    Ready(Arc<Reading>),
    Pending(Task<Arc<Reading>>),
}

/// Why a reading ended early.
enum Stop {
    /// There is nothing to say.
    Empty,
    Failed(String),
}

/// The player went away: end quietly.
fn gone<E>(_: E) -> Stop {
    Stop::Failed("The app is closing.".into())
}

/// Reads until everything was heard. Replacing or stopping the session drops
/// this future, and with it the request in progress.
async fn run(
    this: &WeakEntity<SpeechPlayer>,
    prepared: Prepared,
    start: Start,
    cx: &mut AsyncApp,
) -> Result<(), Stop> {
    let reading = match prepared {
        Prepared::Ready(reading) => reading,
        Prepared::Pending(task) => task.await,
    };
    let pieces = pieces::split(&reading, start, pieces::LIMITS);
    if pieces.is_empty() {
        return Err(Stop::Empty);
    }
    let count = pieces.len();
    // The device opens while the first sentence is made.
    let (mut chunks, open) = this
        .update(cx, |this, cx| {
            if let Some(session) = &mut this.session {
                if let Some(first) = pieces[0].segments.first() {
                    session.block = first.block;
                }
                session.reading = Some(reading);
                session.pieces = pieces;
            }
            cx.notify();
            (this.request(0), this.backend.open)
        })
        .map_err(gone)?;
    let output = cx
        .background_spawn(async move { open() })
        .await
        .map_err(|e| {
            log::warn!("read aloud has no audio output: {e}");
            Stop::Failed(NO_DEVICE.into())
        })?;
    this.update(cx, |this, _| {
        if let Some(session) = &mut this.session {
            session.output = Some(output);
        }
    })
    .map_err(gone)?;

    for piece in 0..count {
        if piece > 0 {
            // One piece ahead: request the next once the previous is audible.
            wait(this, cx, |s| s.timeline.started(piece - 1, s.position())).await?;
            chunks = this
                .update(cx, |this, _| this.request(piece))
                .map_err(gone)?;
        }
        let Some(mut chunks) = chunks.take() else {
            return Err(Stop::Failed("The text could not be sent.".into()));
        };
        loop {
            let chunk = select_biased! {
                chunk = chunks.next() => Some(chunk),
                _ = cx.background_executor().timer(TICK).fuse() => None,
            };
            let more = match chunk {
                Some(None) => break,
                Some(Some(chunk)) => Some(chunk.map_err(Stop::Failed)?),
                None => None,
            };
            this.update(cx, |this, cx| {
                if let Some(chunk) = more {
                    this.queue(piece, chunk, cx);
                }
                this.tick(cx);
            })
            .map_err(gone)?;
        }
    }
    // Closing the feed lets the output finish.
    let audible = this
        .update(cx, |this, _| {
            this.session
                .as_mut()
                .is_some_and(|s| s.feed.take().is_some())
        })
        .map_err(gone)?;
    if !audible {
        return Err(Stop::Failed("The speech model made no sound.".into()));
    }
    wait(this, cx, |s| {
        s.output.as_ref().is_none_or(AudioOutput::finished)
    })
    .await
}

/// Follows the audio until `done`.
async fn wait(
    this: &WeakEntity<SpeechPlayer>,
    cx: &mut AsyncApp,
    done: impl Fn(&Session) -> bool,
) -> Result<(), Stop> {
    loop {
        let done = this
            .update(cx, |this, cx| {
                this.tick(cx);
                this.session.as_ref().is_none_or(&done)
            })
            .map_err(gone)?;
        if done {
            return Ok(());
        }
        cx.background_executor().timer(TICK).await;
    }
}

#[cfg(test)]
#[path = "tests/player.rs"]
mod tests;
