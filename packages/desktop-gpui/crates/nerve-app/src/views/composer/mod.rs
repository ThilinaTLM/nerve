//! The prompt composer, as in the web app: a card with the editor and a
//! toolbar (attach · profile · model · permissions · skills · sub-agents ·
//! context · mic · stop · send), prompt suggestions and the activity chips
//! above it, queued prompts, slash commands and `@` mention completion.

mod chips;
mod completions;
mod drops;
mod edit;
mod island;
mod pickers;

pub use self::edit::EditTarget;

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, AppContext, ClickEvent, Context, Entity, FocusHandle, Focusable, HighlightStyle,
    InteractiveElement, IntoElement, MouseButton, ParentElement, PathPromptOptions, Render,
    ScrollHandle, StatefulInteractiveElement, Styled, Subscription, Task, WeakEntity, Window, div,
    prelude::FluentBuilder, px, rems,
};
use nerve_client::DaemonTarget;
use nerve_ui::Atom;
use nerve_ui::components::tree::DraggedTreeItems;

use crate::git_ui::pr_card::DraggedPullRequest;
use crate::launches::types::EntryRef;
use crate::panels::git::GitKey;
use nerve_ui::prelude::*;
use nerve_ui::style::CONTENT_INSET;

pub(crate) use self::chips::{island_frame, latest_segment, stop_button};
use self::completions::CompletionPopup;
pub(crate) use self::island::{
    AgentEntry, AgentState, CommandEntry, HeaderActions, HeaderLayout, HeaderModel, Section,
    SuggestionEntry, render_header,
};
use self::pickers::Pickers;
use crate::agent_view::ComposerControls;
use crate::composer::completion::{
    SlashCommand, highlight_ranges, parse_slash, path_reference, quote_ranges,
};
use crate::composer::drafts;
use crate::composer::mentions::{MentionKind, recognize_mentions};
use crate::composer::state::{ComposerState, ComposerStateEvent, Target};
use crate::files::FilePath;
use crate::store::{Connection, Store, StoreEvent};
use crate::tabs::TabKey;
use crate::views::transcript::LatestLink;
use crate::voice::VoiceRecorder;

/// The floating panel that is open, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Panel {
    Profile,
    Model,
    Permission,
    Skills,
    Agents,
    Context,
    /// An island list (agents, commands) or the suggestions overflow.
    Activity(Section),
}

enum Voice {
    Idle,
    Recording {
        recorder: VoiceRecorder,
        /// Re-renders the level meter; also sends once the recording stops.
        _tick: Task<()>,
        send_after: bool,
    },
    Transcribing {
        _task: Task<()>,
    },
}

pub struct Composer {
    store: Entity<Store>,
    state: Entity<ComposerState>,
    input: Entity<TextArea>,
    pickers: Pickers,
    panel: Option<Panel>,
    completion: Option<CompletionPopup>,
    /// Token start the user dismissed with Escape; stays closed until it changes.
    completion_dismissed: Option<usize>,
    completion_task: Option<Task<()>>,
    completion_scroll: ScrollHandle,
    input_scroll: ScrollHandle,
    voice: Voice,
    /// Attachments being uploaded.
    uploading: usize,
    error: Option<String>,
    target: Option<Target>,
    was_busy: bool,
    daemon: DaemonTarget,
    /// The active transcript's "Jump to latest" state, set by the workspace.
    latest: Option<(Entity<LatestLink>, Subscription)>,
    /// The "Jump to latest" segment is rendered (shown, or sliding out).
    latest_mounted: bool,
    /// Stop is rendered (shown, or collapsing out of the toolbar).
    stop_mounted: bool,
    /// Older settled rows of the open island list are unfolded.
    show_folded: bool,
    header_layout: std::rc::Rc<HeaderLayout>,
    /// A sent message being edited (`edit.rs`); its text replaces the draft.
    edit: Option<EditTarget>,
    _subscriptions: Vec<Subscription>,
}

impl Composer {
    pub fn new(store: Entity<Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let daemon = store.read(cx).daemon.clone();
        let state = cx.new(|cx| ComposerState::new(store.clone(), cx));
        let input = cx.new(|cx| {
            let mut input = TextArea::new(cx)
                .placeholder("Ask the local Nerve agent")
                .submit_on_enter(true);
            input.set_atom_recognizer(Rc::new(mention_atoms), cx);
            input
        });
        let pickers = Pickers::new(cx.entity().downgrade(), window, cx);
        let mut subscriptions = vec![
            cx.subscribe_in(&input, window, Self::on_input_event),
            cx.observe(&store, |this, _, cx| this.sync_target(cx)),
            cx.subscribe(&store, |this, _, event, cx| {
                // A draft's first message went out; its text is spent.
                if let StoreEvent::DraftSent { conversation_id } = event
                    && this.target == Some(Target::Conversation(conversation_id.clone()))
                {
                    this.input.update(cx, |input, cx| input.clear(cx));
                }
            }),
            cx.observe_in(&state, window, |this, _, window, cx| {
                this.refresh_open_picker(window, cx);
                cx.notify();
            }),
            cx.subscribe(&state, |this, _, event, cx| match event {
                ComposerStateEvent::Error(text) => {
                    this.error = Some(text.clone());
                    cx.notify();
                }
            }),
        ];
        subscriptions.extend(pickers.subscribe(window, cx));
        let mut this = Self {
            store,
            state,
            input,
            pickers,
            panel: None,
            completion: None,
            completion_dismissed: None,
            completion_task: None,
            completion_scroll: ScrollHandle::new(),
            input_scroll: ScrollHandle::new(),
            voice: Voice::Idle,
            uploading: 0,
            error: None,
            target: None,
            was_busy: false,
            daemon,
            latest: None,
            latest_mounted: false,
            stop_mounted: false,
            show_folded: false,
            header_layout: Default::default(),
            edit: None,
            _subscriptions: subscriptions,
        };
        this.sync_target(cx);
        this
    }

    /// The settings and catalogs the composer works from.
    pub fn state(&self) -> &Entity<ComposerState> {
        &self.state
    }

    fn weak(&self, cx: &Context<Self>) -> WeakEntity<Self> {
        cx.entity().downgrade()
    }

    /// The project the composer works in: the active tab's, else the
    /// selected one.
    fn project_id(&self, cx: &App) -> Option<String> {
        let store = self.store.read(cx);
        store
            .active_conversation()
            .and_then(|id| store.summary(id))
            .map(|s| s.project_id.clone())
            .or_else(|| store.tabs.active_draft().map(|d| d.project_id.clone()))
            .or_else(|| store.selected_project.clone())
    }

    /// Follows the active transcript's "Jump to latest" (the workspace calls
    /// this when the active tab changes).
    pub fn set_latest(&mut self, latest: Option<Entity<LatestLink>>, cx: &mut Context<Self>) {
        let current = self.latest.as_ref().map(|(l, _)| l.entity_id());
        if current == latest.as_ref().map(|l| l.entity_id()) {
            return;
        }
        // A new conversation does not inherit the previous one's exit.
        self.latest_mounted = false;
        self.latest = latest.map(|latest| {
            let observe = cx.observe(&latest, |_, _, cx| cx.notify());
            (latest, observe)
        });
        cx.notify();
    }

    fn conversation_id(&self) -> Option<&str> {
        match &self.target {
            Some(Target::Conversation(id)) => Some(id),
            _ => None,
        }
    }

    /// Follows the active tab: loads its settings and suggestions, closes panels.
    fn sync_target(&mut self, cx: &mut Context<Self>) {
        let store = self.store.read(cx);
        let target = match store.tabs.active() {
            // The sub-agent on screen, when the tab shows one.
            Some(TabKey::Conversation(id)) => Some(Target::Conversation(
                store.viewed_conversation().unwrap_or(id).to_string(),
            )),
            Some(TabKey::Draft(id)) => store.tabs.draft(id).map(|d| Target::Draft {
                id: d.id.clone(),
                project_id: d.project_id.clone(),
            }),
            Some(
                TabKey::Diagram(_)
                | TabKey::LaunchOutput(_)
                | TabKey::GitDiff(_)
                | TabKey::PullRequest(_),
            )
            | None => None,
        };
        let busy = store.is_busy(cx);
        let connected = store.connection == Connection::Connected;
        let project = self.project_id(cx);
        if target != self.target {
            self.target = target.clone();
            // An edit belongs to its conversation's tab.
            self.edit = None;
            self.panel = None;
            self.completion = None;
            self.error = None;
            // Each conversation and draft keeps its own unsent text.
            let text = target
                .as_ref()
                .and_then(|t| drafts::load(t, cx))
                .unwrap_or_default();
            self.input
                .update(cx, |input, cx| input.load_document(text, cx));
        }
        // A finished turn can change what is worth suggesting (git state).
        if self.was_busy && !busy {
            self.state.update(cx, |s, cx| s.invalidate_suggestions(cx));
        }
        self.was_busy = busy;
        if connected && let Some(target) = target {
            let conversation = self.conversation_id().map(str::to_string);
            self.state.update(cx, |s, cx| {
                s.ensure_target(&target, cx);
                if let Some(project) = &project {
                    s.ensure_project(project, cx);
                    if s.suggestions(project, conversation.as_deref()).is_none() {
                        s.load_suggestions(project, conversation.as_deref(), cx);
                    }
                }
            });
        }
        cx.notify();
    }

    fn on_input_event(
        &mut self,
        _: &Entity<TextArea>,
        event: &TextAreaEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TextAreaEvent::Submit => self.send(window, cx),
            TextAreaEvent::Changed => {
                if let Some(target) = self.target.clone()
                    && self.edit.is_none()
                {
                    let text = self.input.read(cx).text().to_string();
                    drafts::save(&target, &text, cx);
                    if let Target::Draft { id, .. } = &target {
                        let has_text = !text.trim().is_empty();
                        self.store
                            .update(cx, |s, cx| s.set_draft_has_text(id, has_text, cx));
                    }
                }
                self.update_highlights(cx);
                self.update_completion(cx);
                cx.notify();
            }
            TextAreaEvent::CursorMoved => self.update_completion(cx),
            TextAreaEvent::RevealCaret => self.reveal_caret(cx),
            TextAreaEvent::Navigate(key) => self.completion_navigate(*key, window, cx),
            TextAreaEvent::PasteImage { bytes, format } => {
                let mime = format!("image/{}", format!("{format:?}").to_lowercase());
                self.upload(None, mime, bytes.clone(), cx);
            }
            TextAreaEvent::DropPaths(paths) => self.insert_paths(paths, cx),
        }
    }

    fn update_highlights(&mut self, cx: &mut Context<Self>) {
        let c = cx.theme().colors.clone();
        let style = HighlightStyle {
            color: Some(c.text.accent),
            background_color: Some(c.info.background),
            ..Default::default()
        };
        // Quotes as in the web editor: muted text on the hover tint.
        let quote = HighlightStyle {
            color: Some(c.text.muted),
            background_color: Some(c.ghost.hover),
            ..Default::default()
        };
        let text = self.input.read(cx).text();
        let mut highlights: Vec<_> = quote_ranges(text).into_iter().map(|r| (r, quote)).collect();
        highlights.extend(highlight_ranges(text).into_iter().map(|r| (r, style)));
        self.input
            .update(cx, |input, cx| input.set_highlights(highlights, cx));
    }

    // --- availability --------------------------------------------------------

    /// Why the composer cannot take a prompt right now, as its placeholder.
    fn placeholder(&self, cx: &App) -> &'static str {
        let store = self.store.read(cx);
        let summary = self.conversation_id().and_then(|id| store.summary(id));
        let compacting = self.compacting(cx);
        if let Some(pending) = summary.and_then(|s| s.pending_input.as_ref()) {
            return match pending.kind.to_string().as_str() {
                "approval" => "Approval required before the agent can continue",
                "plan_review" => "Review the plan in the transcript before the agent can continue",
                _ => "Reply in the transcript before the agent can continue",
            };
        }
        if compacting {
            return "Compacting context…";
        }
        if store.is_busy(cx) {
            return "Queue a prompt for the next agent turn";
        }
        "Ask the local Nerve agent"
    }

    fn compacting(&self, cx: &App) -> bool {
        let Some(id) = self.conversation_id() else {
            return false;
        };
        let store = self.store.read(cx);
        store.thread_for(id, cx).is_some_and(|t| {
            t.read(cx).compaction.as_ref().is_some_and(|c| {
                matches!(
                    c.status.to_string().as_str(),
                    "queued" | "running" | "stopping"
                )
            })
        })
    }

    fn blocked_for_review(&self, cx: &App) -> bool {
        let store = self.store.read(cx);
        self.conversation_id()
            .and_then(|id| store.summary(id))
            .is_some_and(|s| s.pending_input.is_some())
    }

    fn can_edit(&self, cx: &App) -> bool {
        let store = self.store.read(cx);
        store.connection == Connection::Connected
            && self.target.is_some()
            && self.project_id(cx).is_some()
            && !self.blocked_for_review(cx)
            && !self.compacting(cx)
    }

    /// What the composer allows on the conversation on screen.
    fn controls(&self, cx: &App) -> ComposerControls {
        let viewing_agent = self.store.read(cx).viewing_agent().is_some();
        ComposerControls::of(viewing_agent, self.can_edit(cx))
    }

    // --- actions -------------------------------------------------------------

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Voice::Recording { send_after, .. } = &mut self.voice {
            // Enter while dictating: transcribe, then send.
            *send_after = true;
            self.stop_recording(cx);
            return;
        }
        let _ = window;
        if self.completion.is_some() {
            return self.completion_navigate(NavKey::Enter, window, cx);
        }
        self.submit(cx);
    }

    /// Sends the composer text, or runs it as a slash command.
    fn submit(&mut self, cx: &mut Context<Self>) {
        if self.submit_edit(cx) {
            return;
        }
        let text = self.input.read(cx).text().trim().to_string();
        if text.is_empty() || !self.controls(cx).send {
            return;
        }
        if let Some(command) = parse_slash(&text) {
            self.run_slash(command, cx);
            self.input.update(cx, |input, cx| input.clear(cx));
            return;
        }
        let (launch, from_draft) = match &self.target {
            Some(Target::Draft { id, project_id }) => {
                (Some(self.state.read(cx).draft_launch(id, project_id)), true)
            }
            _ => (None, false),
        };
        let sent = self
            .store
            .update(cx, |store, cx| store.submit(text, launch, cx));
        if sent {
            self.error = None;
            // A draft keeps its text until its conversation exists (the store
            // says so with `DraftSent`), so a failed create loses nothing.
            if !from_draft {
                self.input.update(cx, |input, cx| input.clear(cx));
            }
        }
    }

    /// Sends a suggestion's prompt as is (queued while the agent runs).
    fn send_text(&mut self, text: String, cx: &mut Context<Self>) {
        if !self.controls(cx).send {
            return;
        }
        let launch = match &self.target {
            Some(Target::Draft { id, project_id }) => {
                Some(self.state.read(cx).draft_launch(id, project_id))
            }
            _ => None,
        };
        self.store
            .update(cx, |store, cx| store.submit(text, launch, cx));
    }

    fn run_slash(&mut self, command: SlashCommand, cx: &mut Context<Self>) {
        let Some(target) = self.target.clone() else {
            return;
        };
        match command {
            SlashCommand::Plan => self
                .state
                .update(cx, |s, cx| s.set_profile(&target, "planning", cx)),
            SlashCommand::Profile(name) => self
                .state
                .update(cx, |s, cx| s.set_profile(&target, &name, cx)),
            SlashCommand::Compact => {
                if let Some(id) = self.conversation_id().map(str::to_string) {
                    self.store.update(cx, |s, cx| s.compact(id, cx));
                }
            }
            SlashCommand::Abort => self.store.update(cx, |s, cx| s.stop(cx)),
            SlashCommand::New => self.store.update(cx, |s, cx| s.new_draft(None, cx)),
        }
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        self.store.update(cx, |store, cx| store.stop(cx));
    }

    /// Replaces the composer text (e.g. "Edit" on a queued prompt).
    pub fn set_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.set_text(text, cx));
        window.focus(&self.input.focus_handle(cx), cx);
    }

    /// Appends `text` as a new paragraph (suggestion drafts, quotes).
    pub fn append_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.input.read(cx).text().trim_end().to_string();
        let next = if current.is_empty() {
            text.to_string()
        } else {
            format!("{current}\n\n{text}")
        };
        self.set_text(next, window, cx);
    }

    /// Quotes a message in the composer (the web's `quoteInComposer`): the
    /// Markdown blockquote goes after the current text, a blank line apart,
    /// with the caret on a fresh paragraph below it.
    pub fn quote(&mut self, quoted: &str, window: &mut Window, cx: &mut Context<Self>) {
        if quoted.is_empty() {
            return;
        }
        let current = self.input.read(cx).text().trim_end().to_string();
        let prefix = if current.is_empty() {
            String::new()
        } else {
            format!("{current}\n\n")
        };
        self.set_text(format!("{prefix}{quoted}\n\n"), window, cx);
    }

    // --- attachments ---------------------------------------------------------

    fn attach(&mut self, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Attach".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await {
                let _ = this.update(cx, |this, cx| this.insert_paths(&paths, cx));
            }
        })
        .detach();
    }

    /// Inserts `@<path> ` at the cursor, a project-relative path or an
    /// absolute one, which the mention recognizer turns into a chip. A
    /// folder ends in `/`, as completion inserts it.
    pub fn insert_mention(&mut self, path: &str, is_dir: bool, cx: &mut Context<Self>) {
        let path = if is_dir && !path.ends_with('/') {
            format!("{path}/")
        } else {
            path.to_string()
        };
        self.insert_reference(&format!("{} ", path_reference(&path)), cx);
    }

    /// Mentions the project files dragged here from the Files panel.
    fn mention_dropped(&mut self, items: &DraggedTreeItems<FilePath>, cx: &mut Context<Self>) {
        let files = self.store.read(cx).files.clone();
        let mentions: Vec<(String, bool)> = items
            .items
            .iter()
            .map(|key| {
                let is_dir = files
                    .read(cx)
                    .cache()
                    .and_then(|c| c.entry(key.as_str()))
                    .is_some_and(|e| e.is_dir());
                (key.as_str().to_string(), is_dir)
            })
            .collect();
        for (path, is_dir) in mentions {
            self.insert_mention(&path, is_dir, cx);
        }
    }

    /// The daemon is local, so files are referenced where they are.
    fn insert_paths(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let text: String = paths
            .iter()
            .map(|p| format!("{} ", path_reference(&p.to_string_lossy())))
            .collect();
        self.insert_reference(&text, cx);
    }

    fn insert_reference(&mut self, text: &str, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| {
            let before = &input.text()[..input.cursor_offset()];
            let pad = if before.is_empty() || before.ends_with(char::is_whitespace) {
                ""
            } else {
                " "
            };
            input.insert_at_cursor(&format!("{pad}{text}"), cx);
        });
    }

    /// Pasted images have no file: save them through the daemon.
    fn upload(
        &mut self,
        name: Option<String>,
        mime: String,
        bytes: Vec<u8>,
        cx: &mut Context<Self>,
    ) {
        let daemon = self.daemon.clone();
        self.uploading += 1;
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            nerve_client::upload_attachment(&daemon, name.as_deref(), &mime, &bytes)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.uploading -= 1;
                match result {
                    Ok(path) => {
                        let text = format!("{} ", path_reference(&path.to_string_lossy()));
                        this.insert_reference(&text, cx);
                    }
                    Err(e) => this.error = Some(format!("Could not attach the image: {e:#}")),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Scrolls the composer's own scroll area so the caret line is visible.
    fn reveal_caret(&mut self, cx: &mut Context<Self>) {
        let Some(caret) = self.input.read(cx).caret_bounds() else {
            return;
        };
        let view = self.input_scroll.bounds();
        // Keep a little context around the caret line.
        let margin = px(4.);
        let mut offset = self.input_scroll.offset();
        if caret.top() < view.top() + margin {
            offset.y += view.top() + margin - caret.top();
        } else if caret.bottom() > view.bottom() - margin {
            offset.y -= caret.bottom() - (view.bottom() - margin);
        } else {
            return;
        }
        offset.y = offset.y.min(px(0.));
        self.input_scroll.set_offset(offset);
        cx.notify();
    }

    // --- voice ---------------------------------------------------------------

    fn toggle_recording(&mut self, cx: &mut Context<Self>) {
        match self.voice {
            Voice::Idle => self.start_recording(cx),
            Voice::Recording { .. } => self.stop_recording(cx),
            Voice::Transcribing { .. } => self.cancel_recording(cx),
        }
        cx.notify();
    }

    fn start_recording(&mut self, cx: &mut Context<Self>) {
        match VoiceRecorder::start() {
            Ok(recorder) => {
                let tick = cx.spawn(async move |this, cx| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(120))
                            .await;
                        let capped = this
                            .update(cx, |this, cx| {
                                this.sync_dictation_chip(cx);
                                cx.notify();
                                matches!(&this.voice, Voice::Recording { recorder, .. } if recorder.is_capped())
                            })
                            .unwrap_or(true);
                        if capped {
                            let _ = this.update(cx, |this, cx| this.stop_recording(cx));
                            break;
                        }
                    }
                });
                self.voice = Voice::Recording {
                    recorder,
                    _tick: tick,
                    send_after: false,
                };
                // The chip marks where the transcript will go.
                self.input.update(cx, |input, cx| {
                    let at = input.cursor_offset();
                    let chip = Atom {
                        range: at..at,
                        label: "Listening".into(),
                        icon: IconName::Mic,
                        icon_color: TextColor::Status(Tone::Destructive),
                        title: None,
                    };
                    input.set_inline_chip(at, chip, cx);
                });
                self.sync_dictation_chip(cx);
                self.error = None;
            }
            Err(e) => self.error = Some(format!("Could not start the microphone: {e:#}")),
        }
    }

    fn cancel_recording(&mut self, cx: &mut Context<Self>) {
        if let Voice::Recording { recorder, .. } = std::mem::replace(&mut self.voice, Voice::Idle) {
            recorder.cancel();
        }
        self.voice = Voice::Idle;
        self.sync_dictation_chip(cx);
        cx.notify();
    }

    fn stop_recording(&mut self, cx: &mut Context<Self>) {
        let Voice::Recording {
            recorder,
            send_after,
            ..
        } = std::mem::replace(&mut self.voice, Voice::Idle)
        else {
            return;
        };
        let recording = match recorder.stop() {
            Ok(recording) => recording,
            Err(e) => {
                self.error = Some(format!("Recording failed: {e:#}"));
                self.sync_dictation_chip(cx);
                cx.notify();
                return;
            }
        };
        let daemon = self.daemon.clone();
        let job = cx.background_executor().spawn(async move {
            nerve_client::transcribe(&daemon, recording.wav, recording.duration)
        });
        let task = cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                if !matches!(this.voice, Voice::Transcribing { .. }) {
                    return; // cancelled
                }
                this.voice = Voice::Idle;
                match result {
                    Ok(text) if !text.trim().is_empty() => {
                        this.insert_transcript(text.trim(), cx);
                        if send_after {
                            this.submit(cx);
                        }
                    }
                    Ok(_) => this.error = Some("Nothing was heard".into()),
                    Err(e) => this.error = Some(format!("Dictation failed: {e}")),
                }
                this.sync_dictation_chip(cx);
                cx.notify();
            });
        });
        self.voice = Voice::Transcribing { _task: task };
        self.sync_dictation_chip(cx);
        cx.notify();
    }

    /// Inserts a transcript where dictation started (the inline chip), or at
    /// the caret if the chip is gone.
    fn insert_transcript(&mut self, text: &str, cx: &mut Context<Self>) {
        let text = format!("{text} ");
        let replaced = self.input.update(cx, |input, cx| {
            let at = input.inline_chip_offset()?;
            let before = &input.text()[..at];
            let pad = if before.is_empty() || before.ends_with(char::is_whitespace) {
                ""
            } else {
                " "
            };
            input.replace_inline_chip(&format!("{pad}{text}"), cx)
        });
        if replaced.is_none() {
            self.insert_reference(&text, cx);
        }
    }

    // --- panels --------------------------------------------------------------

    fn toggle_panel(&mut self, panel: Panel, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel == Some(panel) {
            self.close_panel(window, cx);
            return;
        }
        self.panel = Some(panel);
        self.show_folded = false;
        self.completion = None;
        if panel == Panel::Context
            && let Some(id) = self.conversation_id().map(str::to_string)
        {
            self.state.update(cx, |s, cx| s.load_usage(&id, cx));
        }
        self.open_picker(panel, window, cx);
        cx.notify();
    }

    fn close_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panel = None;
        window.focus(&self.input.focus_handle(cx), cx);
        cx.notify();
    }

    /// A dismiss callback for [`Popover::on_dismiss`].
    fn dismiss_handler(&self, cx: &Context<Self>) -> impl Fn(&mut Window, &mut App) + 'static {
        let this = self.weak(cx);
        move |window, cx| {
            let _ = this.update(cx, |this, cx| this.close_panel(window, cx));
        }
    }
}

impl Focusable for Composer {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Render for Composer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let store = self.store.read(cx);
        let busy = store.is_busy(cx);
        let connected = store.connection == Connection::Connected;
        // Also while the conversation waits on sub-agents or background
        // commands, as on the web.
        let stoppable = self.conversation_id().is_some() && store.has_stoppable_work(cx);
        let stopping = self
            .conversation_id()
            .and_then(|id| store.thread_for(id, cx))
            .is_some_and(|t| t.read(cx).stopping);
        let can_edit = self.can_edit(cx);
        let controls = self.controls(cx);
        let viewing_agent = self.store.read(cx).viewing_agent().is_some();
        let recording = matches!(self.voice, Voice::Recording { .. });
        let transcribing = matches!(self.voice, Voice::Transcribing { .. });
        // As on the web, Send stays solid while the editor is empty; an
        // empty prompt is simply not sent.
        let can_send = controls.send && !store.sending && !transcribing;
        let store_error = store.error.clone();
        let pending_kind = self
            .conversation_id()
            .and_then(|id| store.summary(id))
            .and_then(|s| s.pending_input.as_ref())
            .map(|p| p.kind.to_string());
        let planning = self
            .target
            .as_ref()
            .and_then(|t| self.state.read(cx).view(t))
            .and_then(|v| v.profile.as_deref())
            == Some("planning");
        let placeholder = self.placeholder(cx);
        self.input.update(cx, |input, cx| {
            input.set_placeholder(placeholder, cx);
            input.set_disabled(!controls.editor && connected, cx);
        });

        // The card's edge says who the composer waits for.
        let edge = match pending_kind.as_deref() {
            Some("approval") | Some("plan_review") => c.warning.border,
            Some(_) => c.info.border,
            None if self.edit.is_some() => c.info.fg,
            None if planning => c.info.fg,
            // No focus ring: the caret shows where typing goes.
            None => c.border.default,
        };
        let error = self.error.clone().or(store_error);
        let max_height =
            (window.viewport_size().height * 0.4).min(rems(20.).to_pixels(window.rem_size()));
        let send_label = if self.edit.is_some() {
            "Send edited message"
        } else if recording {
            "Transcribe and send prompt"
        } else if busy {
            "Queue prompt"
        } else {
            "Send prompt"
        };

        let divider = || {
            div()
                .flex_none()
                .mx_0p5()
                .h(rems(1.))
                .w(px(1.))
                .bg(c.border.default)
        };
        let toolbar = h_flex()
            .w_full()
            .gap_0p5()
            .px_1p5()
            .pb_1p5()
            .items_center()
            .child(if self.uploading > 0 {
                // In place of the button, so the composer keeps its height.
                div()
                    .id("composer-attaching")
                    .flex_none()
                    .size(ControlSize::Large.height())
                    .flex()
                    .items_center()
                    .justify_center()
                    .tooltip(Tooltip::text("Attaching…"))
                    .child(
                        Spinner::new()
                            .size(IconSize::Medium)
                            .color(TextColor::Muted),
                    )
                    .into_any_element()
            } else {
                IconButton::new(
                    "composer-attach",
                    IconName::Paperclip,
                    "Attach images or files",
                )
                .size(ControlSize::Large)
                .icon_size(IconSize::Large)
                .disabled(!controls.editor)
                .on_click(cx.listener(|this, _, _, cx| this.attach(cx)))
                .into_any_element()
            })
            .child(divider())
            // The pickers give way (clipped) before the send button does on
            // narrow panes; the web's compact toolbar is not built yet.
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .gap_0p5()
                    .children(self.render_pickers(can_edit, window, cx)),
            )
            .children(self.render_context_badge(window, cx))
            .child(divider())
            .child(self.render_mic(controls.editor, cx))
            .children(self.render_stop(stoppable, stopping, cx))
            .child(
                IconButton::new("composer-send", IconName::ArrowUp, send_label)
                    .style(ButtonStyle::Solid)
                    .size(ControlSize::Large)
                    .icon_size(IconSize::Large)
                    .disabled(!can_send)
                    .on_click(
                        cx.listener(|this, _: &ClickEvent, window, cx| this.send(window, cx)),
                    ),
            );

        let header = self.render_header(controls.suggestions, window, cx);
        let drop_target = c.drop_target;
        let surface = v_flex()
            .id("composer-surface")
            // Rows dragged from the Files panel become mention chips.
            .drag_over::<DraggedTreeItems<FilePath>>(move |style, _, _, _| style.bg(drop_target))
            .on_drop(
                cx.listener(|this, items: &DraggedTreeItems<FilePath>, _, cx| {
                    this.mention_dropped(items, cx)
                }),
            )
            // So are pull requests dragged from the Pull Requests panel.
            .drag_over::<DraggedPullRequest>(move |style, _, _, _| style.bg(drop_target))
            .on_drop(cx.listener(|this, pr: &DraggedPullRequest, _, cx| {
                this.insert_reference(&format!("@{} ", pr.url), cx)
            }))
            // Launch definitions from the Launches panel.
            .drag_over::<DraggedTreeItems<EntryRef>>(move |style, _, _, _| style.bg(drop_target))
            .on_drop(
                cx.listener(|this, items: &DraggedTreeItems<EntryRef>, _, cx| {
                    this.launches_dropped(items, cx)
                }),
            )
            // And changed files from the Git panel.
            .drag_over::<DraggedTreeItems<GitKey>>(move |style, _, _, _| style.bg(drop_target))
            .on_drop(
                cx.listener(|this, items: &DraggedTreeItems<GitKey>, _, cx| {
                    this.changes_dropped(items, cx)
                }),
            )
            .w_full()
            .rounded_lg()
            .border_1()
            .border_color(edge)
            .bg(c.surface.card)
            .shadow_sm()
            .children(self.render_edit_band(cx))
            .child(
                div()
                    .relative()
                    .child(
                        div()
                            .id("composer-scroll")
                            .px_3()
                            .pt_2p5()
                            .pb_1p5()
                            // As in the web: about three lines tall when empty,
                            // growing to 40% of the window (at most 20rem).
                            .min_h(rems(5.75))
                            .max_h(max_height)
                            .cursor_text()
                            .on_click(cx.listener(|this, _, window, cx| {
                                window.focus(&this.input.focus_handle(cx), cx)
                            }))
                            .overflow_y_scroll()
                            .track_scroll(&self.input_scroll)
                            .text_role(TextRole::Body)
                            .text_color(c.text.default)
                            // A sub-agent takes prompts only from its lead.
                            .when(viewing_agent, |el| el.opacity(0.5))
                            .child(self.input.clone()),
                    )
                    .child(Scrollbar::new(
                        "composer-scrollbar",
                        self.input_scroll.clone(),
                    ))
                    .when(viewing_agent, |el| {
                        // The web's editor overlay: the way back, centred.
                        el.child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    Button::new("composer-back-to-lead", "Back to lead")
                                        .icon(IconName::ArrowLeft)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.store.update(cx, |s, cx| s.leave_agent(cx));
                                        })),
                                ),
                        )
                    }),
            )
            .child(toolbar);

        // The web's composer: `padding-block: 0.65rem` and a 0.55rem gap
        // between the header row (empty or not) and the card. With the
        // transcript's end padding this is the space below the last row.
        v_flex()
            .id("composer")
            .w_full()
            .flex_none()
            .px(CONTENT_INSET)
            .py(rems(0.65))
            .bg(c.surface.editor)
            .on_mouse_down(MouseButton::Left, |_, _, _| {})
            // Escape the editor did not use leaves edit mode.
            .when(self.edit.is_some(), |el| {
                el.on_action(
                    cx.listener(|this, _: &nerve_ui::text_area::Escape, window, cx| {
                        this.cancel_edit(window, cx)
                    }),
                )
            })
            .child(
                v_flex()
                    .w_full()
                    .gap_1p5()
                    .when_some(error, |el, error| {
                        el.child(
                            h_flex()
                                .gap_1()
                                .items_start()
                                .child(
                                    div().flex_1().min_w_0().child(
                                        Label::new(error)
                                            .role(TextRole::Caption)
                                            .color(Tone::Destructive),
                                    ),
                                )
                                .child(
                                    IconButton::new("composer-error-close", IconName::X, "Dismiss")
                                        .size(ControlSize::Small)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.error = None;
                                            this.store.update(cx, |s, cx| {
                                                s.error = None;
                                                cx.notify();
                                            });
                                        })),
                                ),
                        )
                    })
                    .child(
                        v_flex()
                            .w_full()
                            .gap(rems(0.55))
                            .child(header)
                            .child(surface),
                    ),
            )
            .children(self.render_completion(window, cx))
    }
}

/// The composer's chips: recognised `@…` mentions, with the web's icons
/// (files green, directories and images blue).
fn mention_atoms(text: &str) -> Vec<Atom> {
    recognize_mentions(text)
        .into_iter()
        .map(|m| {
            let (icon, color) = match m.kind {
                MentionKind::File => (IconName::File, TextColor::from(Tone::Success)),
                MentionKind::Directory => (IconName::Folder, Tone::Info.into()),
                MentionKind::Image => (IconName::Image, Tone::Info.into()),
                MentionKind::PullRequest => (IconName::GitPullRequest, TextColor::Muted),
                MentionKind::Issue => (IconName::CircleAlert, TextColor::Muted),
                MentionKind::Skill => (IconName::Sparkles, TextColor::Muted),
                MentionKind::Tool => (IconName::Wrench, TextColor::Muted),
                MentionKind::AgentProfile => (IconName::Users, TextColor::Muted),
                MentionKind::LaunchDefinition => (IconName::Terminal, TextColor::Muted),
            };
            Atom {
                range: m.range,
                label: m.label.into(),
                icon,
                icon_color: color,
                title: Some(m.title.into()),
            }
        })
        .collect()
}

/// Reaches the window's composer from other views (the Files panel's
/// "Mention in conversation", drops on the composer).
#[derive(Clone)]
pub struct ComposerHost(WeakEntity<Composer>);

impl gpui::Global for ComposerHost {}

/// Makes `composer` the one [`ComposerHost`] calls reach.
pub fn install_composer_host(composer: WeakEntity<Composer>, cx: &mut App) {
    cx.set_global(ComposerHost(composer));
}

impl ComposerHost {
    /// Mentions `path` in the active composer and focuses it. `false` when
    /// there is no composer.
    pub fn insert_mention(path: &str, is_dir: bool, window: &mut Window, cx: &mut App) -> bool {
        let Some(host) = cx.try_global::<ComposerHost>().cloned() else {
            return false;
        };
        host.0
            .update(cx, |composer, cx| {
                composer.insert_mention(path, is_dir, cx);
                window.focus(&composer.focus_handle(cx), cx);
            })
            .is_ok()
    }
}
