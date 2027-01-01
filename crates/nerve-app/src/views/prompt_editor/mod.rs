//! `PromptEditor`: the prompt composer's editor as a reusable entity — a
//! [`TextArea`] with `@` mention chips and completion, dictation, reference
//! drops and attachments. The composer and the `ask_user` answer
//! field both use it.
//!
//! # Using it
//!
//! ```ignore
//! let editor = cx.new(|cx| {
//!     PromptEditor::new(
//!         hub.clone(),
//!         "Type your answer",
//!         // Per instance: the editor may belong to a sub-agent's conversation,
//!         // not the active tab. Called whenever the editor needs it.
//!         Rc::new(move |_cx| PromptContext {
//!             project_id: Some(project_id.clone()),
//!             conversation_id: Some(conversation_id.clone()),
//!             target: Some(Target::Conversation(conversation_id.clone())),
//!             state: ComposerHost::state(_cx), // enables mentioned skills; optional
//!         }),
//!         cx,
//!     )
//!     .with_style(EditorStyle { min_height: 5.75, max_height: 12., ..Default::default() })
//! });
//! cx.subscribe(&editor, |this, _, event: &PromptEditorEvent, cx| match event { .. }).detach();
//! cx.observe(&editor, |_, _, cx| cx.notify()).detach(); // re-render the mic on voice changes
//! ```
//!
//! * Render the editor entity as a child (`.child(editor.clone())`): the
//!   scrolling editor area with its scrollbar, plus the completion popup
//!   (a deferred overlay), the Escape (cancels dictation) and Alt+V (toggle
//!   dictation) handlers. Size it with [`EditorStyle`].
//! * Mention chips: a double-click or F2 opens one as its text, and a mention
//!   becomes a chip once the caret leaves it (`nerve_ui`'s `text_area/chips.rs`).
//! * Mic: `editor.update(cx, |e, cx| e.render_mic("my-mic", ControlSize::Large, enabled, cx))`
//!   returns the button (right-click cancels); place it anywhere. It is
//!   disabled, with the tooltip "Voice recording is active elsewhere", while
//!   another editor records ([`crate::voice::VoiceLock`]).
//! * Drops: `PromptEditor::with_drops(container, &editor, cx)` adds the
//!   drag-over tint and drop handlers (Files, Pull Requests, Launches and Git
//!   panels' items become mention chips) to any element.
//! * Events: [`PromptEditorEvent::Changed`], `Submit` (Enter with the popup
//!   closed, or after "transcribe, then send"), `Template` (only with
//!   [`PromptEditor::with_templates`]), `Error(String)` to show and
//!   `Recording`, which clears it.
//! * Send buttons call [`PromptEditor::request_submit`]: while recording it
//!   stops, transcribes, inserts the text and only then emits `Submit`;
//!   otherwise it emits `Submit` at once.
//! * Text: [`text`](PromptEditor::text), [`set_text`](PromptEditor::set_text),
//!   [`load_document`](PromptEditor::load_document),
//!   [`clear`](PromptEditor::clear),
//!   [`set_disabled`](PromptEditor::set_disabled),
//!   [`set_placeholder`](PromptEditor::set_placeholder), `Focusable`.
//!
//! Files: `completion` (the popup), `templates` (the `/` list), `drops` (reference drops, inserts and
//! attachments), `dictation` (voice).

mod completion;
mod dictation;
mod drops;
mod readiness;
mod templates;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, HighlightStyle,
    InteractiveElement, IntoElement, ParentElement, Render, ScrollHandle,
    StatefulInteractiveElement, Styled, Subscription, Task, Window, actions, div, px, rems,
};
use nerve_client::contracts::PromptTemplate;
use nerve_ui::prelude::*;
use nerve_ui::text_area::{EditingMenu, Escape};
use nerve_ui::{Atom, AtomRecognizer};

use self::completion::CompletionPopup;
use self::dictation::Voice;
use self::templates::{Offered, TemplateList};
use crate::composer::completion::{highlight_ranges, quote_ranges};
use crate::composer::mentions::{MentionKind, recognize_mentions};
use crate::composer::state::{ComposerState, Target};
use crate::hub::{Hub, HubEvent};
use crate::launches::projection::definition_label;
use crate::local_file::LocalFile;
pub use dictation::ToolbarState;
pub(crate) use dictation::bind_keys;

actions!(prompt_editor, [ToggleDictation]);

/// What completion needs to know about the conversation the editor belongs to.
#[derive(Clone, Default)]
pub struct PromptContext {
    /// Searched for `@` mentions; none disables mention search.
    pub project_id: Option<String>,
    /// Scopes mention search (sub-agents, queued tools).
    pub conversation_id: Option<String>,
    /// Where a mentioned skill is switched on.
    pub target: Option<Target>,
    /// The catalogs and settings; without it mentioned skills stay as they are.
    pub state: Option<Entity<ComposerState>>,
}

/// Looked up when the editor needs it, so one editor can follow the active
/// tab and another stay on a fixed conversation.
pub type ContextProvider = Rc<dyn Fn(&App) -> PromptContext>;

/// Sizes of the scrolling editor area. Heights are in rems.
#[derive(Clone, Copy, Debug)]
pub struct EditorStyle {
    pub min_height: f32,
    pub max_height: f32,
    /// Also at most this fraction of the window height.
    pub max_window_fraction: Option<f32>,
    pub pad_x: f32,
    pub pad_top: f32,
    pub pad_bottom: f32,
}

impl Default for EditorStyle {
    /// The composer's: about three lines, up to 40% of the window (≤ 20rem).
    fn default() -> Self {
        Self {
            min_height: 5.75,
            max_height: 20.,
            max_window_fraction: Some(0.4),
            pad_x: 0.75,
            pad_top: 0.625,
            pad_bottom: 0.375,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptEditorEvent {
    Changed,
    /// The user submitted (Enter, or transcription finished for "send").
    Submit,
    /// What happened to a template, to show until the text changes.
    Template(TemplateNotice),
    /// Something to tell the user (microphone, upload, skills).
    Error(String),
    /// Recording started: an earlier error no longer holds.
    Recording,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TemplateNotice {
    pub text: String,
    /// The template just deleted and its project, for Undo.
    pub deleted: Option<(PromptTemplate, Option<String>)>,
}

pub struct PromptEditor {
    pub(crate) hub: Entity<Hub>,
    input: Entity<TextArea>,
    context: ContextProvider,
    /// Set where `/command` inserts a prompt template.
    templates: Option<Offered>,
    template_list: Option<TemplateList>,
    style: EditorStyle,
    completion: Option<CompletionPopup>,
    /// Token start the user dismissed with Escape; stays closed until it changes.
    completion_dismissed: Option<usize>,
    completion_task: Option<Task<()>>,
    completion_scroll: ScrollHandle,
    input_scroll: ScrollHandle,
    voice: Voice,
    dictation: Entity<readiness::DictationStatus>,
    disabled: bool,
    /// Uploads under way, by the conversation or draft each is for.
    uploads: Vec<Option<Target>>,
    /// Launch definition id → chip text, filled from the launch catalogs.
    launch_chips: LaunchChips,
    atom_recognizer: AtomRecognizer,
    _subscriptions: Vec<Subscription>,
}

/// What a launch mention chip shows once its definition id resolves.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LaunchChip {
    /// The definition's label, or its command when unnamed.
    label: String,
    /// Hover text: the command.
    title: String,
}

type LaunchChips = Rc<RefCell<HashMap<String, LaunchChip>>>;

impl EventEmitter<PromptEditorEvent> for PromptEditor {}

impl PromptEditor {
    pub fn new(
        hub: Entity<Hub>,
        placeholder: impl Into<gpui::SharedString>,
        context: ContextProvider,
        cx: &mut Context<Self>,
    ) -> Self {
        dictation::bind_keys(cx);
        Self::release_voice_on_drop(cx);
        let launch_chips: LaunchChips = Rc::new(RefCell::new(HashMap::new()));
        let chips = launch_chips.clone();
        let atom_recognizer: AtomRecognizer =
            Rc::new(move |text| mention_atoms(text, &chips.borrow()));
        let recognizer = atom_recognizer.clone();
        let input = cx.new(|cx| {
            let mut input = TextArea::new(cx)
                .placeholder(placeholder)
                .submit_on_enter(true)
                .edit_chips_as_text();
            input.set_atom_recognizer(recognizer, cx);
            input
        });
        let launches = hub.read(cx).launches.clone();
        let dictation = readiness::dictation_status(&hub, cx);
        let subscriptions = vec![
            // The mic's title and action follow whether dictation can record.
            cx.observe(&dictation, |_, _, cx| cx.notify()),
            cx.subscribe(&input, Self::on_input_event),
            cx.subscribe(&hub, |this, _, event, cx| {
                if let HubEvent::WorkbenchNotice { event_type, data } = event
                    && event_type == "completion.changed"
                {
                    this.completions_changed(data["projectId"].as_str(), cx);
                }
            }),
            // Renames and catalog loads relabel launch chips already in the text.
            cx.observe(&launches, |this, _, cx| this.refresh_launch_chips(cx)),
            // Other editors' recordings enable and disable the mic.
            cx.observe_global::<crate::voice::VoiceLock>(|_, cx| cx.notify()),
        ];
        let mut this = Self {
            hub,
            input,
            context,
            templates: None,
            template_list: None,
            style: EditorStyle::default(),
            completion: None,
            completion_dismissed: None,
            completion_task: None,
            completion_scroll: ScrollHandle::new(),
            input_scroll: ScrollHandle::new(),
            voice: Voice::Idle,
            dictation,
            disabled: false,
            uploads: Vec::new(),
            launch_chips,
            atom_recognizer,
            _subscriptions: subscriptions,
        };
        this.refresh_launch_chips(cx);
        this
    }

    /// Relabels launch mentions from the loaded catalogs; the prompt keeps
    /// the `@launch:<id>` text, only the chip changes.
    fn refresh_launch_chips(&mut self, cx: &mut Context<Self>) {
        let next: HashMap<String, LaunchChip> = {
            let hub = self.hub.read(cx);
            let model = hub.launches.read(cx);
            model
                .all_definitions()
                .map(|definition| {
                    (
                        definition.id.clone(),
                        LaunchChip {
                            label: definition_label(definition).text,
                            title: definition.command.clone(),
                        },
                    )
                })
                .collect()
        };
        if *self.launch_chips.borrow() == next {
            return;
        }
        *self.launch_chips.borrow_mut() = next;
        let recognizer = self.atom_recognizer.clone();
        self.input
            .update(cx, |input, cx| input.set_atom_recognizer(recognizer, cx));
        cx.notify();
    }

    pub fn with_style(mut self, style: EditorStyle) -> Self {
        self.style = style;
        self
    }

    // --- text ------------------------------------------------------------------

    pub fn selected_text<'a>(&self, cx: &'a App) -> Option<&'a str> {
        self.input.read(cx).selected_text()
    }

    pub fn text<'a>(&self, cx: &'a App) -> &'a str {
        self.input.read(cx).text()
    }

    /// Replaces the text (an undoable edit), caret at the end.
    pub fn set_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.set_text(text, cx));
    }

    /// Replaces the text and forgets the undo history (switching documents).
    pub fn load_document(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.load_document(text, cx));
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.clear(cx));
    }

    /// No-op when unchanged, so it can be called from render.
    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        self.disabled = disabled;
        self.input
            .update(cx, |input, cx| input.set_disabled(disabled, cx));
    }

    pub fn set_style(&mut self, style: EditorStyle, cx: &mut Context<Self>) {
        self.style = style;
        cx.notify();
    }

    /// No-op when unchanged, so it can be called from render.
    pub fn set_placeholder(
        &mut self,
        placeholder: impl Into<gpui::SharedString>,
        cx: &mut Context<Self>,
    ) {
        self.input
            .update(cx, |input, cx| input.set_placeholder(placeholder, cx));
    }

    /// Attachments of the conversation on screen are being uploaded.
    pub fn uploading(&self, cx: &App) -> bool {
        !self.uploads.is_empty() && self.uploads.contains(&self.context(cx).target)
    }

    /// The user's Send: while recording it stops, transcribes and submits
    /// after inserting the text; with the completion popup open it picks the
    /// row; otherwise it emits [`PromptEditorEvent::Submit`].
    pub fn request_submit(&mut self, cx: &mut Context<Self>) {
        if self.mark_send_after_transcription(cx) {
            return;
        }
        if self.completion.is_some() || self.template_list.is_some() {
            return self.completion_navigate(NavKey::Enter, cx);
        }
        cx.emit(PromptEditorEvent::Submit);
    }

    fn context(&self, cx: &App) -> PromptContext {
        (self.context)(cx)
    }

    fn on_input_event(
        &mut self,
        _: Entity<TextArea>,
        event: &TextAreaEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            TextAreaEvent::Submit => self.request_submit(cx),
            // Single-line fields only.
            TextAreaEvent::SubmitBackward => {}
            TextAreaEvent::Changed => {
                self.update_highlights(cx);
                self.update_completion(cx);
                cx.emit(PromptEditorEvent::Changed);
                cx.notify();
            }
            TextAreaEvent::CursorMoved => self.update_completion(cx),
            TextAreaEvent::RevealCaret => {
                self.reveal_caret(cx);
                // Only now is it known where the caret is after typing.
                if self.template_list.is_some() {
                    cx.notify();
                }
            }
            TextAreaEvent::Navigate(key) => self.completion_navigate(*key, cx),
            TextAreaEvent::PasteImage { bytes, format } => {
                self.upload(None, *format, bytes.clone(), cx);
            }
            TextAreaEvent::DropPaths(paths) => {
                let files = paths.iter().cloned().map(LocalFile::new).collect();
                self.attach_files(files, cx);
            }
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

    /// Scrolls the editor's own scroll area so the caret line is visible.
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
}

impl Focusable for PromptEditor {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Render for PromptEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        let style = self.style;
        let mut max_height = rems(style.max_height).to_pixels(window.rem_size());
        if let Some(fraction) = style.max_window_fraction {
            max_height = max_height.min(window.viewport_size().height * fraction);
        }
        div()
            .on_children_prepainted(self.track_area())
            .id("prompt-editor")
            .relative()
            .w_full()
            // Escape the editor did not use (no popup open) cancels dictation;
            // otherwise it travels on to the owner.
            .on_action(cx.listener(|this, _: &Escape, _, cx| {
                if this.dictating() {
                    this.cancel_recording(cx);
                } else {
                    cx.propagate();
                }
            }))
            .on_action(cx.listener(|this, _: &ToggleDictation, _, cx| {
                if !this.disabled {
                    this.toggle_recording(cx);
                }
            }))
            .child(
                div()
                    .id("composer-scroll")
                    .max_h(max_height)
                    .cursor_text()
                    .on_click(cx.listener(|this, _, window, cx| {
                        window.focus(&this.input.focus_handle(cx), cx)
                    }))
                    .overflow_y_scroll()
                    .track_scroll(&self.input_scroll)
                    .text_role(TextRole::Body)
                    .text_color(c.text.default)
                    // The padding is inside: the menu's touch area covers it,
                    // and a scroll area adds its own padding to what its
                    // children cover.
                    .child(
                        div()
                            .id("composer-text")
                            .relative()
                            .w_full()
                            .px(rems(style.pad_x))
                            .pt(rems(style.pad_top))
                            .pb(rems(style.pad_bottom))
                            .min_h(rems(style.min_height))
                            .editing_menu(&self.input)
                            .child(self.input.clone()),
                    ),
            )
            .child(Scrollbar::new(
                "composer-scrollbar",
                self.input_scroll.clone(),
            ))
            .children(self.render_completion(cx))
            .children(self.render_templates(window, cx))
    }
}

/// The editor's chips: recognised `@…` mentions, with the web's icons
/// (files green, directories and images blue). A launch mention whose id is
/// in `launches` shows the definition's name and command, as the web does.
fn mention_atoms(text: &str, launches: &HashMap<String, LaunchChip>) -> Vec<Atom> {
    recognize_mentions(text)
        .into_iter()
        .map(|m| {
            let (icon, color) = match m.kind {
                MentionKind::File => (IconName::File, TextColor::from(Tone::Success)),
                MentionKind::Directory => (IconName::Folder, Tone::Info.into()),
                MentionKind::Image => (IconName::Image, Tone::Info.into()),
                MentionKind::Repository => (IconName::GitBranch, TextColor::Muted),
                MentionKind::Worktree => (IconName::FolderTree, TextColor::Muted),
                MentionKind::PullRequest => (IconName::GitPullRequest, TextColor::Muted),
                MentionKind::Issue => (IconName::CircleDot, TextColor::Muted),
                MentionKind::Skill => (IconName::Sparkles, TextColor::Muted),
                MentionKind::Tool => (IconName::Wrench, TextColor::Muted),
                MentionKind::AgentProfile => (IconName::Users, TextColor::Muted),
                MentionKind::LaunchDefinition => (IconName::Terminal, TextColor::Muted),
            };
            let (label, title) = match m.kind {
                MentionKind::LaunchDefinition => match launches.get(&m.label) {
                    Some(chip) => (chip.label.clone(), chip.title.clone()),
                    None => (m.label, m.title),
                },
                _ => (m.label, m.title),
            };
            Atom {
                range: m.range,
                label: label.into(),
                icon,
                icon_color: color,
                title: Some(title.into()),
                live: None,
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
