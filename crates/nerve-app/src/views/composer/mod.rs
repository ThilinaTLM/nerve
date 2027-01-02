//! The prompt composer, as in the web app: a card with the editor and a
//! toolbar (attach · profile · model · permissions · skills · sub-agents ·
//! context · mic · stop · send), prompt suggestions and the activity chips
//! above it, queued prompts, prompt templates and `@` mention completion.
//! A narrow composer keeps the model, context, mic, stop and send, and puts
//! the other pickers behind one settings button.

pub mod active;
mod branches;
mod chips;
mod context;
mod conversation_settings;
mod edit;
mod island;
mod pickers;

pub use self::edit::EditTarget;
pub use self::pickers::CycleValue;

pub(crate) use conversation_settings::PROFILES as COMPACTION_PROFILES;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, Entity, FocusHandle, Focusable,
    InteractiveElement, IntoElement, MouseButton, ParentElement, Render,
    StatefulInteractiveElement, Styled, Subscription, Task, WeakEntity, Window, div,
    prelude::FluentBuilder, px, rems,
};
use nerve_client::contracts::CompactionOperationStatus;
use nerve_ui::prelude::*;
use nerve_ui::style::CONTENT_INSET;

pub(crate) use self::chips::{island_frame, latest_segment, stop_button};
pub(crate) use self::island::{
    HeaderActions, HeaderLayout, HeaderModel, Section, SuggestionEntry, WorkEntry, WorkState,
    render_header,
};
use self::pickers::Pickers;
use crate::agent_view::ComposerControls;
use crate::capabilities::capabilities;
use crate::composer::drafts;
use crate::composer::state::{ComposerState, ComposerStateEvent, Target};
use crate::hub::{Hub, HubEvent};
use crate::local_storage::ChangedElsewhere;
use crate::model::assign;
use crate::project_index::ConversationsChanged;
use crate::tabs::{PreviewSection, TabKey};
use crate::views::prompt_editor::{
    EditorStyle, PromptContext, PromptEditor, PromptEditorEvent, TemplateNotice, ToolbarState,
};
use crate::views::transcript::LatestLink;

/// Narrower than this (in rems), the composer has the compact toolbar.
const COMPACT_WIDTH: f32 = 30.;
/// How many input levels a phone shows while recording: about four seconds.
const WAVEFORM_BARS: usize = 36;
/// A phone's composer while nothing is written: one line.
const RESTING_EDITOR: EditorStyle = EditorStyle {
    min_height: 2.75,
    max_height: 2.75,
    max_window_fraction: None,
    pad_x: 1.25,
    pad_top: 0.7,
    pad_bottom: 0.3,
};
/// A phone's composer in use: it grows with the text and leaves room for the
/// transcript above the keyboard.
const PHONE_EDITOR: EditorStyle = EditorStyle {
    min_height: 2.75,
    max_height: 9.,
    max_window_fraction: Some(0.2),
    ..RESTING_EDITOR
};

/// The phone layout is on (the workspace follows the window's width).
fn is_phone_layout() -> bool {
    nerve_ui::phone::touch_sizes()
}

/// The floating panel that is open, if any.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Panel {
    Profile,
    Model,
    Permission,
    Skills,
    Agents,
    /// The compact toolbar's list of the pickers it has no room for.
    Settings,
    Context,
    /// An island list (agents, commands) or the suggestions overflow.
    Activity(Section),
}

pub struct Composer {
    hub: Entity<Hub>,
    state: Entity<ComposerState>,
    /// The editor (`views/prompt_editor`) with its dictation, completion and drops.
    editor: Entity<PromptEditor>,
    /// What the editor's completion works from, kept current by `sync_target`.
    context: Rc<RefCell<PromptContext>>,
    pickers: Pickers,
    panel: Option<Panel>,
    /// The composer is narrower than [`COMPACT_WIDTH`].
    compact: bool,
    /// On a phone, until the user turns to it: one line without the pickers.
    resting: bool,
    /// The editor has a phone's size.
    phone_editor: bool,
    /// The editor had the focus when the open panel took it.
    return_focus: bool,
    error: Option<String>,
    /// What happened to a template, and the text it is shown for.
    notice: Option<(TemplateNotice, String)>,
    target: Option<Target>,
    was_busy: bool,
    /// The active transcript's "Jump to latest" state, set by the workspace.
    latest: Option<(Entity<LatestLink>, Subscription)>,
    /// The "Jump to latest" segment is rendered (shown, or sliding out).
    latest_mounted: bool,
    /// Stop is rendered (shown, or collapsing out of the toolbar).
    stop_mounted: bool,
    /// Older settled rows of the open island list are unfolded.
    show_folded: bool,
    header_layout: std::rc::Rc<HeaderLayout>,
    /// Runs while the open list has running times to count.
    activity_tick: Option<Task<()>>,
    /// A sent message being edited (`edit.rs`); its text replaces the draft.
    edit: Option<EditTarget>,
    /// The session-details button just copied (shows a check for 1.2 s).
    session_copied: bool,
    session_copied_generation: u32,
    /// The next-request preview being fetched, if any.
    preview_busy: Option<PreviewSection>,
    /// Bumped when the target changes, so a late preview result is ignored.
    preview_generation: u64,
    editor_state: ToolbarState,
    /// The input levels of the recording, latest last, for a phone's waveform.
    levels: VecDeque<f32>,
    header_fit: FitHeight,
    editor_fit: FitHeight,
    toolbar_fit: FitHeight,
    /// Observes the conversation on screen and its lead.
    observed: Vec<Subscription>,
    _subscriptions: Vec<Subscription>,
}

impl Composer {
    pub fn new(hub: Entity<Hub>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let state = cx.new(|cx| ComposerState::new(hub.clone(), cx));
        let weak = cx.weak_entity();
        cx.set_global(active::ActiveComposer(weak));
        let context = Rc::new(RefCell::new(PromptContext {
            state: Some(state.clone()),
            ..Default::default()
        }));
        let editor = cx.new(|cx| {
            let provider = context.clone();
            PromptEditor::new(
                hub.clone(),
                "Ask the local Nerve agent",
                Rc::new(move |_| provider.borrow().clone()),
                cx,
            )
            .with_templates(cx)
        });
        let pickers = Pickers::new(cx.entity().downgrade(), window, cx);
        let index = hub.read(cx).index.clone();
        let mut subscriptions = vec![
            cx.subscribe(&editor, Self::on_editor_event),
            // Voice and upload state show in the toolbar.
            cx.observe(&editor, |this, editor, cx| {
                let toolbar = editor.read(cx).toolbar_state(cx);
                this.record_level(toolbar.level());
                if assign(&mut this.editor_state, toolbar) {
                    cx.notify();
                }
            }),
            cx.observe(&hub.read(cx).open.clone(), |this, _, cx| {
                this.sync_target(cx)
            }),
            cx.observe(&index, |this, _, cx| this.sync_target(cx)),
            cx.subscribe(&index, |this, _, changed: &ConversationsChanged, cx| {
                if this.project_id(cx).as_ref() == Some(&changed.project_id) {
                    this.sync_target(cx);
                }
            }),
            cx.observe(&hub.read(cx).connection.clone(), |this, _, cx| {
                this.sync_target(cx)
            }),
            // Suggestions such as "Commit 3 changes" follow the git state.
            cx.observe(&hub.read(cx).git.clone(), |this, _, cx| {
                this.state.update(cx, |s, cx| s.invalidate_suggestions(cx))
            }),
            cx.observe(&hub.read(cx).send_state.clone(), |_, _, cx| cx.notify()),
            // The same draft edited or sent in another browser tab.
            cx.observe_global::<ChangedElsewhere>(|this, cx| {
                let changed =
                    (this.target.as_ref()).is_some_and(|t| drafts::changed_elsewhere(t, cx));
                if changed && this.edit.is_none() {
                    this.restore_draft(cx);
                }
            }),
            cx.subscribe(&hub, |this, _, event, cx| {
                // A draft's first message went out; its text is spent.
                if let HubEvent::DraftSent { conversation_id } = event
                    && this.target == Some(Target::Conversation(conversation_id.clone()))
                {
                    this.editor.update(cx, |editor, cx| editor.clear(cx));
                }
            }),
            cx.observe_in(&state, window, |this, _, window, cx| {
                // It may have dropped what the target needs.
                this.load_target(cx);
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
        let header = Region::new("ComposerHeader", Self::header_region, cx);
        let toolbar = Region::new("ComposerToolbar", Self::render_toolbar, cx);
        let editor_fit = FitHeight::new(&editor, cx);
        let mut this = Self {
            hub,
            state,
            editor,
            context,
            pickers,
            panel: None,
            compact: false,
            resting: false,
            phone_editor: false,
            return_focus: false,
            error: None,
            notice: None,
            target: None,
            was_busy: false,
            latest: None,
            latest_mounted: false,
            stop_mounted: false,
            show_folded: false,
            header_layout: Default::default(),
            activity_tick: None,
            edit: None,
            session_copied: false,
            session_copied_generation: 0,
            preview_busy: None,
            preview_generation: 0,
            editor_state: ToolbarState::default(),
            levels: VecDeque::new(),
            header_fit: FitHeight::new(&header, cx),
            editor_fit,
            toolbar_fit: FitHeight::new(&toolbar, cx),
            observed: Vec::new(),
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
        let hub = self.hub.read(cx);
        hub.active_conversation(cx)
            .and_then(|id| hub.summary(id, cx))
            .map(|s| s.project_id.clone())
            .or_else(|| hub.tabs(cx).active_draft().map(|d| d.project_id.clone()))
            .or_else(|| hub.selected_project(cx).map(str::to_string))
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

    /// The conversation or draft whose failed commands the composer shows.
    fn error_key(&self) -> Option<&str> {
        match self.target.as_ref()? {
            Target::Conversation(id) | Target::Draft { id, .. } => Some(id),
        }
    }

    /// Follows the active tab: loads its settings and suggestions, closes panels.
    fn sync_target(&mut self, cx: &mut Context<Self>) {
        let hub = self.hub.read(cx);
        let target = match hub.tabs(cx).active() {
            // The sub-agent on screen, when the tab shows one.
            Some(TabKey::Conversation(id)) => Some(Target::Conversation(
                hub.viewed_conversation(cx).unwrap_or(id).to_string(),
            )),
            Some(TabKey::Draft(id)) => hub.tabs(cx).draft(id).map(|d| Target::Draft {
                id: d.id.clone(),
                project_id: d.project_id.clone(),
            }),
            Some(
                TabKey::Diagram(_)
                | TabKey::LaunchOutput(_)
                | TabKey::Command(_)
                | TabKey::GitDiff(_)
                | TabKey::File(_)
                | TabKey::Compare(_)
                | TabKey::PullRequest(_)
                | TabKey::Issue(_)
                | TabKey::RequestPreview(_)
                | TabKey::ToolCall(_)
                | TabKey::History(_)
                | TabKey::Settings(_),
            )
            | None => None,
        };
        let busy = hub.is_busy(cx);
        let project = self.project_id(cx);
        // The conversation on screen, and the lead whose team it belongs to.
        let shown: Vec<_> = [hub.viewed_conversation(cx), hub.viewing_agent(cx)]
            .into_iter()
            .flatten()
            .filter_map(|id| hub.conversation(id, cx))
            .collect();
        self.observed = shown
            .iter()
            .map(|c| cx.observe(c, |_, _, cx| cx.notify()))
            .collect();
        let conversation = match &target {
            Some(Target::Conversation(id)) => Some(id.clone()),
            _ => None,
        };
        *self.context.borrow_mut() = PromptContext {
            project_id: project,
            conversation_id: conversation,
            target: target.clone(),
            state: Some(self.state.clone()),
        };
        if target != self.target {
            self.target = target.clone();
            // An edit belongs to its conversation's tab.
            self.edit = None;
            self.panel = None;
            self.error = None;
            self.notice = None;
            self.session_copied = false;
            self.preview_generation = self.preview_generation.wrapping_add(1);
            self.preview_busy = None;
            // Each conversation and draft keeps its own unsent text.
            let text = target
                .as_ref()
                .and_then(|t| drafts::load(t, cx))
                .unwrap_or_default();
            self.editor
                .update(cx, |editor, cx| editor.load_document(text, cx));
        }
        // A finished turn can change what is worth suggesting (git state).
        if self.was_busy && !busy {
            self.state.update(cx, |s, cx| s.invalidate_suggestions(cx));
            // The open panel shows the tokens, and whether there is something to compact.
            if self.panel == Some(Panel::Context)
                && let Some(id) = self.conversation_id().map(str::to_string)
            {
                self.state.update(cx, |s, cx| s.load_usage(&id, cx));
            }
        }
        self.was_busy = busy;
        self.load_target(cx);
        cx.notify();
    }

    /// Loads the target's settings, project catalogs and suggestions that
    /// are not loaded yet.
    fn load_target(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.target.clone() else {
            return;
        };
        if !self.hub.read(cx).is_connected(cx) {
            return;
        }
        let project = self.project_id(cx);
        let conversation = self.conversation_id().map(str::to_string);
        self.state.update(cx, |s, cx| {
            s.ensure_target(&target, cx);
            if let Some(project) = &project {
                s.ensure_project(project, cx);
                s.load_suggestions(project, conversation.as_deref(), cx);
            }
        });
    }

    fn on_editor_event(
        &mut self,
        _: Entity<PromptEditor>,
        event: &PromptEditorEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            PromptEditorEvent::Submit => self.submit(cx),
            PromptEditorEvent::Changed => {
                let text = self.editor.read(cx).text(cx);
                if self.notice.as_ref().is_some_and(|(_, about)| about != text) {
                    self.notice = None;
                    cx.notify();
                }
                if let Some(target) = self.target.clone()
                    && self.edit.is_none()
                {
                    let text = self.editor.read(cx).text(cx).to_string();
                    drafts::save(&target, &text, cx);
                    if let Target::Draft { id, .. } = &target {
                        let has_text = !text.trim().is_empty();
                        self.hub
                            .update(cx, |s, cx| s.set_draft_has_text(id, has_text, cx));
                    }
                }
            }
            PromptEditorEvent::Template(notice) => {
                self.notice = Some((notice.clone(), self.editor.read(cx).text(cx).to_string()));
                cx.notify();
            }
            PromptEditorEvent::Error(text) => {
                self.error = Some(text.clone());
                cx.notify();
            }
            PromptEditorEvent::Recording => {
                self.error = None;
                cx.notify();
            }
        }
    }

    // --- availability --------------------------------------------------------

    /// Why the composer cannot take a prompt right now, as its placeholder.
    fn placeholder(&self, cx: &App) -> &'static str {
        let hub = self.hub.read(cx);
        let summary = self.conversation_id().and_then(|id| hub.summary(id, cx));
        if let Some(pending) = summary.and_then(|s| s.pending_input.as_ref()) {
            return match pending.kind.to_string().as_str() {
                "approval" => "Approval required before the agent can continue",
                "plan_review" => "Review the plan in the transcript before the agent can continue",
                _ => "Reply in the transcript before the agent can continue",
            };
        }
        // One line, beside the buttons.
        if is_phone_layout() {
            return if hub.is_busy(cx) {
                "Queue a prompt"
            } else {
                "Ask Nerve"
            };
        }
        if matches!(
            self.compaction(cx),
            Some(CompactionOperationStatus::Running | CompactionOperationStatus::Stopping)
        ) {
            return "Queue a prompt to send after compaction";
        }
        if hub.is_busy(cx) {
            return "Queue a prompt for the next agent turn";
        }
        "Ask the local Nerve agent"
    }

    /// How the conversation's latest compaction stands.
    fn compaction(&self, cx: &App) -> Option<CompactionOperationStatus> {
        let conversation = self
            .hub
            .read(cx)
            .conversation(self.conversation_id()?, cx)?;
        let compaction = conversation.read(cx).compaction.as_ref()?;
        Some(compaction.status)
    }

    fn blocked_for_review(&self, cx: &App) -> bool {
        let hub = self.hub.read(cx);
        self.conversation_id()
            .and_then(|id| hub.summary(id, cx))
            .is_some_and(|s| s.pending_input.is_some())
    }

    fn can_edit(&self, cx: &App) -> bool {
        let hub = self.hub.read(cx);
        hub.is_connected(cx)
            && self.target.is_some()
            && self.project_id(cx).is_some()
            && !self.blocked_for_review(cx)
    }

    /// What the composer allows on the conversation on screen.
    fn controls(&self, cx: &App) -> ComposerControls {
        let viewing_agent = self.hub.read(cx).viewing_agent(cx).is_some();
        let mut controls = ComposerControls::of(viewing_agent, self.can_edit(cx));
        // On a phone a request arriving meanwhile does not interrupt typing.
        if is_phone_layout() && self.blocked_for_review(cx) {
            controls.editor = !viewing_agent;
        }
        controls
    }

    // --- actions -------------------------------------------------------------

    /// The Send button (and Enter): while dictating the editor transcribes
    /// first, then reports `Submit`.
    fn send(&mut self, cx: &mut Context<Self>) {
        self.editor
            .update(cx, |editor, cx| editor.request_submit(cx));
    }

    /// Sends the composer text.
    fn submit(&mut self, cx: &mut Context<Self>) {
        // It would go out without the attachment.
        if self.editor.read(cx).uploading(cx) {
            return;
        }
        if self.submit_edit(cx) {
            return;
        }
        let text = self.editor.read(cx).text(cx).trim().to_string();
        if text.is_empty() || !self.controls(cx).send {
            return;
        }
        let (launch, from_draft) = match &self.target {
            Some(Target::Draft { id, project_id }) => {
                (Some(self.state.read(cx).draft_launch(id, project_id)), true)
            }
            _ => (None, false),
        };
        let sent = self.hub.update(cx, |hub, cx| hub.submit(text, launch, cx));
        if sent {
            self.error = None;
            // A draft keeps its text until its conversation exists (the hub
            // says so with `DraftSent`), so a failed create loses nothing.
            if !from_draft {
                self.editor.update(cx, |editor, cx| editor.clear(cx));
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
        self.hub.update(cx, |hub, cx| hub.submit(text, launch, cx));
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        self.hub.update(cx, |hub, cx| hub.stop(cx));
    }

    /// Replaces the composer text (e.g. "Edit" on a queued prompt).
    /// The stop shortcut: the Stop button, when that is enabled.
    pub fn stop_shortcut(&mut self, cx: &mut Context<Self>) {
        let stopping = self
            .conversation_id()
            .and_then(|id| self.hub.read(cx).conversation(id, cx))
            .is_some_and(|c| c.read(cx).stopping);
        if self.conversation_id().is_some() && self.hub.read(cx).has_stoppable_work(cx) && !stopping
        {
            self.stop(cx);
        }
    }

    pub fn set_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.editor
            .update(cx, |editor, cx| editor.set_text(text, cx));
        window.focus(&self.editor.focus_handle(cx), cx);
    }

    /// Appends `text` as a new paragraph (suggestion drafts, quotes).
    pub fn append_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.editor.read(cx).text(cx).trim_end().to_string();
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
        let current = self.editor.read(cx).text(cx).trim_end().to_string();
        let prefix = if current.is_empty() {
            String::new()
        } else {
            format!("{current}\n\n")
        };
        self.set_text(format!("{prefix}{quoted}\n\n"), window, cx);
    }

    /// Starts dictation at the caret, unless it is already running.
    pub fn dictate(&mut self, cx: &mut Context<Self>) {
        self.editor
            .update(cx, |editor, cx| editor.start_dictation(cx));
    }

    // --- attachments ---------------------------------------------------------

    /// Inserts `@<path> ` at the cursor (see [`PromptEditor::insert_mention`]).
    pub fn insert_mention(&mut self, path: &str, is_dir: bool, cx: &mut Context<Self>) {
        self.editor
            .update(cx, |editor, cx| editor.insert_mention(path, is_dir, cx));
    }

    // --- panels --------------------------------------------------------------

    fn toggle_panel(&mut self, panel: Panel, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel == Some(panel) {
            self.close_panel(window, cx);
            return;
        }
        if self.panel.is_none() {
            self.return_focus = self.editor_focused(window, cx);
        }
        self.panel = Some(panel);
        self.show_folded = false;
        if panel == Panel::Context
            && let Some(id) = self.conversation_id().map(str::to_string)
        {
            self.state.update(cx, |s, cx| s.load_usage(&id, cx));
        }
        self.open_picker(panel, window, cx);
        cx.notify();
    }

    /// Follows the composer's width; a panel anchored to a control that just
    /// went away closes.
    fn set_compact(&mut self, compact: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !assign(&mut self.compact, compact) {
            return;
        }
        if self.panel == Some(Panel::Settings) || self.panel.is_some_and(Panel::in_settings) {
            self.close_panel(window, cx);
        }
        cx.notify();
    }

    fn close_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panel = None;
        // On a phone the focus opens the keyboard.
        if !is_phone_layout() || self.return_focus {
            window.focus(&self.editor.focus_handle(cx), cx);
        }
        cx.notify();
    }

    fn editor_focused(&self, window: &Window, cx: &App) -> bool {
        self.editor.focus_handle(cx).contains_focused(window, cx)
    }

    pub fn selected_text(&self, cx: &App) -> Option<String> {
        self.editor.read(cx).selected_text(cx).map(str::to_string)
    }

    /// The user is writing here: a request that arrives waits its turn.
    pub fn typing(&self, window: &Window, cx: &App) -> bool {
        self.editor_focused(window, cx)
    }

    /// Follows whether the composer is in use; called when it renders. The
    /// cached parts change with the next frame.
    fn follow_rest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let resting = is_phone_layout()
            && self.panel.is_none()
            && self.edit.is_none()
            && !self.editor_focused(window, cx)
            && !self.editor.read(cx).is_recording()
            && !self.editor.read(cx).is_transcribing()
            && !self.editor.read(cx).uploading(cx)
            && self.editor.read(cx).text(cx).trim().is_empty();
        if resting == self.resting && self.phone_editor == is_phone_layout() {
            return;
        }
        cx.defer_in(window, move |this, _, cx| {
            this.resting = resting;
            this.phone_editor = is_phone_layout();
            let style = if resting {
                RESTING_EDITOR
            } else if is_phone_layout() {
                PHONE_EDITOR
            } else {
                EditorStyle::default()
            };
            this.editor
                .update(cx, |editor, cx| editor.set_style(style, cx));
            cx.notify();
        });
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
        self.editor.focus_handle(cx)
    }
}

impl Composer {
    fn record_level(&mut self, level: Option<f32>) {
        let Some(level) = level else {
            self.levels.clear();
            return;
        };
        self.levels.push_back(level);
        if self.levels.len() > WAVEFORM_BARS {
            self.levels.pop_front();
        }
    }

    /// A phone's toolbar while dictating. Done is where Dictate was, so that a
    /// second tap there does not send.
    fn dictation_toolbar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let transcribing = self.editor.read(cx).is_transcribing();
        let c = cx.theme().colors.clone();
        let bars = self.levels.iter().map(|level| {
            // Speech is quiet next to the loudest possible sound.
            let height = 0.15 + 1.35 * level.sqrt().min(1.);
            div()
                .flex_none()
                .w(px(3.))
                .h(rems(height))
                .rounded_full()
                .bg(c.destructive.fg)
        });
        let middle = if transcribing {
            Label::new("Transcribing\u{2026}")
                .role(TextRole::Ui)
                .color(TextColor::Muted)
                .into_any_element()
        } else {
            h_flex()
                .flex_1()
                .min_w_0()
                .h(rems(1.5))
                .overflow_hidden()
                .justify_end()
                .gap(px(3.))
                .children(bars)
                .into_any_element()
        };
        let done = if transcribing {
            div()
                .flex_none()
                .size(ControlSize::Large.height())
                .flex()
                .items_center()
                .justify_center()
                .child(Spinner::new().size(IconSize::Large))
                .into_any_element()
        } else {
            IconButton::new(
                "dictation-done",
                IconName::Check,
                "Stop and insert the text",
            )
            .style(ButtonStyle::Solid)
            .size(ControlSize::Large)
            .icon_size(IconSize::Large)
            .on_click(cx.listener(|this, _, _, cx| {
                this.editor
                    .update(cx, |editor, cx| editor.toggle_recording(cx))
            }))
            .into_any_element()
        };
        h_flex()
            .w_full()
            .px_4()
            .pb_4()
            .gap_3()
            .child(
                IconButton::new("dictation-cancel", IconName::X, "Cancel dictation")
                    .style(ButtonStyle::Filled)
                    .size(ControlSize::Large)
                    .icon_size(IconSize::Large)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.editor
                            .update(cx, |editor, cx| editor.cancel_recording(cx))
                    })),
            )
            .child(h_flex().flex_1().min_w_0().justify_center().child(middle))
            .child(done)
            .into_any_element()
    }

    /// The attach button, the pickers, the context badge and the send cluster.
    fn render_toolbar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let editor = self.editor.read(cx);
        if is_phone_layout() && (editor.is_recording() || editor.is_transcribing()) {
            return self.dictation_toolbar(cx);
        }
        let hub = self.hub.read(cx);
        let busy = hub.is_busy(cx);
        // Also while the conversation waits on sub-agents or background
        // commands, as on the web.
        let stoppable = self.conversation_id().is_some() && hub.has_stoppable_work(cx);
        let stopping = self
            .conversation_id()
            .and_then(|id| hub.conversation(id, cx))
            .is_some_and(|t| t.read(cx).stopping);
        let can_edit = self.can_edit(cx);
        let controls = self.controls(cx);
        let compact = self.compact;
        let recording = self.editor.read(cx).is_recording();
        let transcribing = self.editor.read(cx).is_transcribing();
        let uploading = self.editor.read(cx).uploading(cx);
        // As on the web, Send stays solid while the editor is empty; an
        // empty prompt is simply not sent.
        let can_send = controls.send
            && !hub.send_state.read(cx).sending()
            && !transcribing
            && !uploading
            && !self.edit_held(cx);
        let send_label = if self.edit.is_some() {
            "Send edited message"
        } else if recording {
            "Transcribe and send prompt"
        } else if busy {
            "Queue prompt"
        } else {
            "Send prompt"
        };

        // A narrow panel of the desktop leaves the button out: paste and drop
        // still attach there. While files upload a spinner takes its place, so the composer keeps its
        // height.
        let attach = if uploading {
            Some(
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
                    .into_any_element(),
            )
        } else if compact && !is_phone_layout() && capabilities().local_files {
            None
        } else {
            Some(
                IconButton::new(
                    "composer-attach",
                    IconName::Paperclip,
                    "Attach images or files",
                )
                .size(ControlSize::Large)
                .icon_size(IconSize::Large)
                .disabled(!controls.editor)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.editor.update(cx, |editor, cx| editor.attach(cx))
                }))
                .into_any_element(),
            )
        };

        let line = cx.theme().colors.border.default;
        let divider = || div().flex_none().mx_0p5().h(rems(1.)).w(px(1.)).bg(line);
        h_flex()
            .w_full()
            .items_center()
            // Clear of a phone's rounded screen corners.
            .map(|el| match is_phone_layout() {
                true => el.gap_1p5().pl_3().pr_4().pb_4(),
                false => el.gap_0p5().px_1p5().pb_1p5(),
            })
            .children(attach)
            .when(!compact, |el| el.child(divider()))
            // The pickers give way (clipped) before the send button does.
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .gap_0p5()
                    .children(self.render_pickers(can_edit, window, cx)),
            )
            .children(self.render_history_button(cx))
            .children(self.render_context_badge(window, cx))
            .when(!compact, |el| el.child(divider()))
            .child(self.editor.update(cx, |editor, cx| {
                editor.render_mic("composer-mic", ControlSize::Large, controls.editor, cx)
            }))
            .children(self.render_stop(stoppable, stopping, cx))
            .child(
                IconButton::new("composer-send", IconName::ArrowUp, send_label)
                    .style(ButtonStyle::Solid)
                    .size(ControlSize::Large)
                    .icon_size(IconSize::Large)
                    .disabled(!can_send)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.send(cx))),
            )
            .into_any_element()
    }

    /// Beside the one line of a resting composer: Dictate, and Stop while the
    /// agent works.
    fn resting_buttons(&mut self, viewing_agent: bool, cx: &mut Context<Self>) -> AnyElement {
        let hub = self.hub.read(cx);
        let stoppable = self.conversation_id().is_some() && hub.has_stoppable_work(cx);
        let stopping = self
            .conversation_id()
            .and_then(|id| hub.conversation(id, cx))
            .is_some_and(|c| c.read(cx).stopping);
        let enabled = self.controls(cx).editor;
        h_flex()
            .flex_none()
            .pr_4()
            .gap_2()
            .when(!viewing_agent, |el| {
                el.child(self.editor.update(cx, |editor, cx| {
                    editor.render_mic("composer-mic", ControlSize::Large, enabled, cx)
                }))
            })
            .children(self.render_stop(stoppable, stopping, cx))
            .into_any_element()
    }

    /// What happened to a template, with Undo after a delete.
    fn render_notice(&self, docked: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (notice, _) = self.notice.as_ref()?;
        let undo = notice.deleted.as_ref().map(|_| {
            Button::new("template-undo", "Undo")
                .size(ControlSize::Small)
                .on_click(cx.listener(|this, _, window, cx| {
                    window.focus(&this.editor.focus_handle(cx), cx);
                    this.undo_delete(cx)
                }))
        });
        Some(
            h_flex()
                .id("composer-notice")
                .role(gpui::Role::Status)
                .gap_1()
                .min_h(ControlSize::Small.height())
                .when(docked, |el| el.px(CONTENT_INSET))
                .child(
                    Label::new(notice.text.clone())
                        .role(TextRole::Caption)
                        .color(TextColor::Muted),
                )
                .children(undo)
                .into_any_element(),
        )
    }

    fn undo_delete(&mut self, cx: &mut Context<Self>) {
        let Some((template, project)) = self.notice.take().and_then(|(n, _)| n.deleted) else {
            return;
        };
        let templates = self.hub.read(cx).templates.clone();
        let restoring = templates.update(cx, |t, cx| t.restore(&template, project.as_deref(), cx));
        cx.spawn(async move |this, cx| {
            if let Err(error) = restoring.await {
                let _ = this.update(cx, |this, cx| {
                    this.error = Some(error);
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }

    fn header_region(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let suggestions = self.controls(cx).suggestions && !self.resting;
        self.render_header(suggestions, window, cx)
    }
}

/// Lays out its parts, which are cached: it renders on every draw of the
/// window, for each streamed line and keystroke.
impl Render for Composer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        self.follow_rest(window, cx);
        let resting = self.resting;
        let c = cx.theme().colors.clone();
        let hub = self.hub.read(cx);
        let connected = hub.is_connected(cx);
        let controls = self.controls(cx);
        let viewing_agent = hub.viewing_agent(cx).is_some();
        let send_error = self
            .error_key()
            .and_then(|id| hub.send_state.read(cx).error(id))
            .map(str::to_string);
        let pending_kind = self
            .conversation_id()
            .and_then(|id| hub.summary(id, cx))
            .and_then(|s| s.pending_input.as_ref())
            .map(|p| p.kind.to_string());
        let planning = self
            .target
            .as_ref()
            .and_then(|t| self.state.read(cx).view(t))
            .and_then(|v| v.profile.as_deref())
            == Some("planning");
        let placeholder = self.placeholder(cx);
        self.editor.update(cx, |editor, cx| {
            editor.set_placeholder(placeholder, cx);
            editor.set_disabled(!controls.editor && connected, cx);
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
        let error = self.error.clone().or(send_error);
        let docked = is_phone_layout();
        let composer = self.weak(cx);
        let probe = width_probe(move |width, window, cx| {
            let compact = width < window.rem_size() * COMPACT_WIDTH;
            let _ = composer.update(cx, |this, cx| this.set_compact(compact, window, cx));
        });
        let surface = PromptEditor::with_drops(v_flex().id("composer-surface"), &self.editor, cx)
            .relative()
            .child(probe)
            .w_full()
            .border_color(edge)
            .bg(c.surface.card)
            // A phone's composer is the bottom of the screen, not a card.
            .map(|el| match docked {
                true => el.border_t_1(),
                false => el.rounded_lg().border_1().shadow_sm(),
            })
            .children(self.render_edit_band(cx))
            .child(
                div()
                    .relative()
                    .when(resting, |el| el.flex_1().min_w_0())
                    // A sub-agent takes prompts only from its lead.
                    .child(
                        div()
                            .when(viewing_agent, |el| el.opacity(0.5))
                            .child(self.editor_fit.element(window)),
                    )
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
                                            this.hub.update(cx, |s, cx| s.leave_agent(cx));
                                        })),
                                ),
                        )
                    }),
            )
            .when(!resting, |el| {
                el.child(
                    div()
                        .w_full()
                        // Its buttons leave the focus, and so a phone's
                        // keyboard, with the text.
                        .when(is_phone_layout(), |el| {
                            el.capture_any_mouse_down(|_, window, _| window.prevent_default())
                        })
                        .child(self.toolbar_fit.element(window)),
                )
            })
            .when(resting, |el| {
                let handle = self.editor.focus_handle(cx);
                el.flex_row()
                    .items_center()
                    .pt_1p5()
                    .pb_3()
                    // A tap beside the text means the text too.
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        if !window.default_prevented() {
                            window.focus(&handle, cx);
                            window.prevent_default();
                        }
                    })
                    .child(self.resting_buttons(viewing_agent, cx))
            });

        // The web's composer: `padding-block: 0.65rem` and a 0.55rem gap
        // between the header row (empty or not) and the card. With the
        // transcript's end padding this is the space below the last row.
        v_flex()
            .id("composer")
            .key_context("Composer")
            .w_full()
            .flex_none()
            .pt(rems(0.65))
            .when(!docked, |el| el.px(CONTENT_INSET).pb(rems(0.65)))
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
                                .when(docked, |el| el.px(CONTENT_INSET))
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
                                            if let Some(id) = this.error_key() {
                                                let send_state =
                                                    this.hub.read(cx).send_state.clone();
                                                send_state
                                                    .update(cx, |s, cx| s.clear_error(id, cx));
                                            }
                                            cx.notify();
                                        })),
                                ),
                        )
                    })
                    .children(self.render_notice(docked, cx))
                    .children(self.render_branch_strip(cx))
                    .child(
                        v_flex()
                            .w_full()
                            .gap(rems(0.55))
                            .child(
                                div()
                                    .w_full()
                                    .when(docked, |el| el.px(CONTENT_INSET))
                                    .child(self.header_fit.element(window)),
                            )
                            .child(surface),
                    ),
            )
    }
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
    /// The composer's settings and catalogs, for other editors that enable
    /// mentioned skills ([`PromptContext::state`]).
    pub fn state(cx: &App) -> Option<Entity<ComposerState>> {
        let host = cx.try_global::<ComposerHost>()?;
        host.0.upgrade().map(|c| c.read(cx).state.clone())
    }

    /// Adds `text` to the active composer unless it already holds it.
    pub fn append_once(text: &str, window: &mut Window, cx: &mut App) {
        let Some(composer) = cx
            .try_global::<ComposerHost>()
            .and_then(|host| host.0.upgrade())
        else {
            return;
        };
        composer.update(cx, |composer, cx| {
            if !composer.editor.read(cx).text(cx).contains(text) {
                composer.append_text(text, window, cx);
            }
        });
    }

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
