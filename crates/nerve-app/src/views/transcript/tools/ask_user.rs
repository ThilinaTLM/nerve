//! The ask_user card body (`AskUserToolView`, `AskUserQuestion` and
//! `AskUserActions` on the web): one sheet section per question, the same
//! section from the first streamed byte to the recorded answer. Options stay
//! and the choice is marked; the answer field is the only transient control.
//! Send, Dismiss (ends the run) and Dismiss and continue sit in the card
//! footer while the question waits.
//!
//! Answers in progress live in [`AskUserForms`], keyed by the daemon's tool
//! call id, so a card that scrolls away keeps what was typed. A form is
//! dropped once the call settles.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;
use web_time::Instant;

use gpui::{
    AnyElement, App, AppContext, ElementId, Entity, EntityId, FocusHandle, Focusable, FontWeight,
    Global, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder, rems,
};
use nerve_ui::phone;
use nerve_ui::prelude::*;
use nerve_ui::style::radius;
use serde_json::{Map, Value};

use super::super::select::slots;
use super::approval::submit;
use super::card::error_section;
use super::interactive::Waiting;
use super::presentation::interactive::{
    Answer, AnswerDraft, AskPhase, AskQuestion, CONFIRM_TIMEOUT_MS, EnterAction, SendDecision,
    SendGate, StoredDrafts, StoredQuestion, arg_source, ask_user_view, draft_questions,
    enter_action, project_answers, put_stored_call, question_phase, questions_from_interaction,
    send_disabled, send_label,
};
use super::presentation::view::raw_args;
use super::skeleton::bar;
use crate::composer::state::Target;
use crate::local_storage::LocalStorage;
use crate::markdown::MarkdownDoc;
use crate::transcript::rows::{ToolRow, ToolStatus};
use crate::views::composer::ComposerHost;
use crate::views::prompt_editor::{
    ContextProvider, EditorStyle, PromptContext, PromptEditor, PromptEditorEvent,
};
use crate::views::transcript::menu::MenuHost;

/// What the card shows for an ask_user call.
pub(super) struct AskUserParts {
    pub sections: Vec<AnyElement>,
    /// The dismissals and Send, while the question waits.
    pub actions: Option<AnyElement>,
    /// The call was dismissed: the lead chip reads "dismissed".
    pub dismissed: bool,
    /// "2/3 answered" for a completed call with several questions, as the
    /// web's meta chip; `true` when every question was answered.
    pub answered: Option<(SharedString, bool)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Submitting {
    Answer,
    Dismiss(Dismissal),
}

/// What the agent does once its questions are dismissed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Dismissal {
    /// It stops and waits for the next prompt.
    Stop,
    /// It goes on without answers.
    Continue,
}

impl Dismissal {
    fn resolution(self) -> Value {
        let mut resolution =
            serde_json::json!({ "kind": "user_input", "answers": {}, "dismissed": true });
        if self == Self::Stop {
            resolution["stop"] = true.into();
        }
        resolution
    }
}

/// A resolution sent from here, bridging the gap until the stored result
/// arrives through the stream.
#[derive(Clone, Debug)]
enum LocalResolution {
    Answered(HashMap<String, Answer>),
    Dismissed,
}

#[derive(Default)]
struct QuestionDraft {
    option: Option<String>,
    editor: Option<Entity<PromptEditor>>,
    /// "Add detail" opened the answer field of an option question.
    detail_requested: bool,
    /// The field opened by "Add detail" takes focus on its next render.
    focus_pending: bool,
    /// "Speak" opened the field: start recording on its next render.
    speak_pending: bool,
    /// Text restored from a previous session, put in the field when it is
    /// created.
    restored_text: Option<String>,
}

/// One waiting call's answers in progress.
struct AskUserForm {
    tool_call_id: String,
    /// The questions as last rendered, in order.
    question_ids: Vec<String>,
    /// The question the answer panel shows; cards show them all.
    step: usize,
    pending: bool,
    drafts: HashMap<String, QuestionDraft>,
    submitting: Option<Submitting>,
    error: Option<String>,
    resolution: Option<LocalResolution>,
    /// The transcript view, re-rendered when the form changes.
    view: EntityId,
    /// The first answer field took focus once.
    focused: bool,
    /// Send waits for a second press while some questions are unanswered.
    gate: SendGate,
    /// Clock of the gate.
    epoch: Instant,
    send_focus: FocusHandle,
    /// The armed gate moves focus to the Send button on the next render.
    focus_send_pending: bool,
    blur_watched: bool,
    /// Send stopped a recording and waits for the transcript; the editor's
    /// Submit then sends.
    transcribing_for_send: bool,
    /// The conversation the card belongs to (a sub-agent's own).
    conversation_id: String,
    _subscriptions: Vec<Subscription>,
}

impl AskUserForm {
    /// What to keep of the answers in progress.
    fn stored(&self, cx: &App) -> HashMap<String, StoredQuestion> {
        self.drafts
            .iter()
            .map(|(id, d)| {
                let text = match &d.editor {
                    Some(_) => self.draft(id, cx).text,
                    None => d.restored_text.clone().unwrap_or_default(),
                };
                (
                    id.clone(),
                    StoredQuestion {
                        option: d.option.clone(),
                        text,
                        detail: d.detail_requested,
                    },
                )
            })
            .collect()
    }

    fn now_ms(&self) -> u64 {
        self.epoch.elapsed().as_millis() as u64
    }

    fn confirming(&self) -> bool {
        self.gate.confirming(self.now_ms())
    }

    /// A recording or transcription in one of the answer fields. Send stays
    /// enabled and stops it first.
    fn voice_active(&self, cx: &App) -> bool {
        self.editors().any(|e| {
            let e = e.read(cx);
            e.is_recording() || e.is_transcribing()
        })
    }

    fn editors(&self) -> impl Iterator<Item = &Entity<PromptEditor>> {
        self.drafts.values().filter_map(|d| d.editor.as_ref())
    }

    fn draft(&self, id: &str, cx: &App) -> AnswerDraft {
        let draft = self.drafts.get(id);
        AnswerDraft {
            option: draft.and_then(|d| d.option.clone()),
            text: draft
                .and_then(|d| d.editor.as_ref())
                .map(|e| e.read(cx).text(cx).to_string())
                .unwrap_or_default(),
        }
    }

    fn answers(&self, cx: &App) -> Vec<(String, Answer)> {
        let drafts: HashMap<String, AnswerDraft> = self
            .question_ids
            .iter()
            .map(|id| (id.clone(), self.draft(id, cx)))
            .collect();
        let ids: Vec<&str> = self.question_ids.iter().map(String::as_str).collect();
        project_answers(&ids, &drafts)
    }
}

/// Answers in progress per tool call id.
#[derive(Default)]
struct AskUserForms(HashMap<String, Entity<AskUserForm>>);

impl Global for AskUserForms {}

fn form_for(
    tool_call_id: &str,
    conversation_id: &str,
    view: EntityId,
    cx: &mut App,
) -> Entity<AskUserForm> {
    if let Some(form) = cx
        .default_global::<AskUserForms>()
        .0
        .get(tool_call_id)
        .cloned()
    {
        return form;
    }
    let form = cx.new(|cx| AskUserForm {
        tool_call_id: tool_call_id.to_string(),
        question_ids: Vec::new(),
        step: 0,
        pending: false,
        drafts: HashMap::new(),
        submitting: None,
        error: None,
        resolution: None,
        view,
        focused: false,
        gate: SendGate::default(),
        epoch: Instant::now(),
        send_focus: cx.focus_handle(),
        focus_send_pending: false,
        blur_watched: false,
        transcribing_for_send: false,
        conversation_id: conversation_id.to_string(),
        _subscriptions: Vec::new(),
    });
    cx.default_global::<AskUserForms>()
        .0
        .insert(tool_call_id.to_string(), form.clone());
    restore(&form, tool_call_id, cx);
    form
}

/// The key of the unsent answers in `LocalStorage`.
const STORAGE_KEY: &str = "askUser.drafts";

/// Puts the answers kept from an earlier session into a new form.
fn restore(form: &Entity<AskUserForm>, tool_call_id: &str, cx: &mut App) {
    let Some(call) = LocalStorage::get::<StoredDrafts>(cx, STORAGE_KEY)
        .and_then(|mut all| all.remove(tool_call_id))
    else {
        return;
    };
    form.update(cx, |f, _| {
        for (id, stored) in call.questions {
            let draft = f.drafts.entry(id).or_default();
            draft.option = stored.option;
            draft.detail_requested = stored.detail || !stored.text.is_empty();
            draft.restored_text = Some(stored.text).filter(|t| !t.is_empty());
        }
    });
}

/// Saves the form's answers in progress; nothing entered forgets them.
fn persist(form: &Entity<AskUserForm>, cx: &mut App) {
    let (tool_call_id, questions) = {
        let f = form.read(cx);
        (f.tool_call_id.clone(), f.stored(cx))
    };
    let mut all: StoredDrafts = LocalStorage::get(cx, STORAGE_KEY).unwrap_or_default();
    if questions.is_empty() && !all.contains_key(&tool_call_id) {
        return;
    }
    put_stored_call(
        &mut all,
        &tool_call_id,
        questions,
        chrono::Utc::now().timestamp_millis(),
    );
    LocalStorage::set(cx, STORAGE_KEY, &all);
}

/// Forgets a call's saved answers (answered, dismissed or settled).
fn forget(tool_call_id: &str, cx: &mut App) {
    let Some(mut all) = LocalStorage::get::<StoredDrafts>(cx, STORAGE_KEY) else {
        return;
    };
    if all.remove(tool_call_id).is_some() {
        LocalStorage::set(cx, STORAGE_KEY, &all);
    }
}

/// Calls whose stored answers were already looked up this session.
#[derive(Default)]
struct Forgotten(std::collections::HashSet<String>);

impl Global for Forgotten {}

/// A settled call's stored answers go, also when the call was answered while
/// the app was closed. Checked once per call and session.
fn forget_settled(tool_call_id: &str, cx: &mut App) {
    if cx
        .default_global::<Forgotten>()
        .0
        .insert(tool_call_id.to_string())
    {
        forget(tool_call_id, cx);
    }
}

/// Discards any recording or transcription in the form's fields.
fn cancel_voice(form: &Entity<AskUserForm>, cx: &mut App) {
    let editors: Vec<_> = form.read(cx).editors().cloned().collect();
    for editor in editors {
        if editor.read(cx).is_recording() || editor.read(cx).is_transcribing() {
            editor.update(cx, |e, cx| e.cancel_recording(cx));
        }
    }
    form.update(cx, |f, _| f.transcribing_for_send = false);
}

/// The answer field of a question, created on first use. The only place that
/// builds the field's editor: the rest reads its text, focuses it and reacts
/// to its events. `None` while the window has no hub to complete against.
fn answer_editor(
    form: &Entity<AskUserForm>,
    question_id: &str,
    placeholder: &'static str,
    cx: &mut App,
) -> Option<Entity<PromptEditor>> {
    if let Some(editor) = form
        .read(cx)
        .drafts
        .get(question_id)
        .and_then(|d| d.editor.clone())
    {
        return Some(editor);
    }
    let hub = cx.try_global::<MenuHost>()?.hub.clone();
    let (conversation_id, restored) = form.update(cx, |f, _| {
        (
            f.conversation_id.clone(),
            f.drafts
                .get_mut(question_id)
                .and_then(|d| d.restored_text.take())
                .unwrap_or_default(),
        )
    });
    // A sub-agent's conversation is not listed: it shares the selected project.
    let project_id = {
        let hub = hub.read(cx);
        hub.summary(&conversation_id, cx)
            .map(|c| c.project_id.clone())
            .or_else(|| hub.selected_project(cx).map(str::to_string))
    };
    let context: ContextProvider = Rc::new(move |cx| PromptContext {
        project_id: project_id.clone(),
        conversation_id: Some(conversation_id.clone()),
        target: Some(Target::Conversation(conversation_id.clone())),
        state: ComposerHost::state(cx),
    });
    let editor = cx.new(|cx| {
        let mut editor = PromptEditor::new(hub, placeholder, context, cx).with_style(EditorStyle {
            min_height: if phone::touch_sizes() {
                4.25
            } else {
                FIELD_STYLE.min_height
            },
            ..FIELD_STYLE
        });
        if !restored.is_empty() {
            // Before anyone subscribes: no change event, no save.
            editor.load_document(restored, cx);
        }
        editor
    });
    let events = {
        let form = form.downgrade();
        let question_id = question_id.to_string();
        cx.subscribe(&editor, move |_, event: &PromptEditorEvent, cx| {
            let Some(form) = form.upgrade() else {
                return;
            };
            match event {
                PromptEditorEvent::Changed => {
                    let view = form.update(cx, |f, _| {
                        f.gate.reset();
                        f.view
                    });
                    persist(&form, cx);
                    cx.notify(view);
                }
                PromptEditorEvent::Submit => {
                    // After Send stopped a recording the transcript is in:
                    // send. Otherwise it is Enter in the field.
                    if form.update(cx, |f, _| std::mem::take(&mut f.transcribing_for_send)) {
                        send(&form, cx);
                    } else {
                        enter(&form, &question_id, cx);
                    }
                }
                PromptEditorEvent::Error(message) => {
                    let view = form.update(cx, |f, _| {
                        f.error = Some(message.clone());
                        f.transcribing_for_send = false;
                        f.view
                    });
                    cx.notify(view);
                }
                PromptEditorEvent::Recording => {
                    let view = form.update(cx, |f, _| {
                        f.error = None;
                        f.view
                    });
                    cx.notify(view);
                }
                PromptEditorEvent::Template(_) => {}
            }
        })
    };
    // The mic button and the Send label follow the editor's voice state.
    let view = form.read(cx).view;
    let voice = cx.observe(&editor, move |_, cx| cx.notify(view));
    form.update(cx, |form, _| {
        form.drafts
            .entry(question_id.to_string())
            .or_default()
            .editor = Some(editor.clone());
        form._subscriptions.extend([events, voice]);
    });
    Some(editor)
}

/// The answer field's editor: three lines, growing to eight, with room under
/// the text for the mic button.
const FIELD_STYLE: EditorStyle = EditorStyle {
    min_height: 6.75,
    max_height: 14.,
    max_window_fraction: None,
    pad_x: 0.5,
    pad_top: 0.375,
    pad_bottom: 2.,
};

/// Enter in a question's field: on to the next question's field, or Send
/// from the last.
fn enter(form: &Entity<AskUserForm>, question_id: &str, cx: &mut App) {
    let action = {
        let f = form.read(cx);
        let index = f.question_ids.iter().position(|id| id == question_id);
        index.map(|i| {
            (
                enter_action(i, f.question_ids.len()),
                f.question_ids.clone(),
            )
        })
    };
    match action {
        Some((EnterAction::FocusQuestion(next), ids)) => {
            let view = form.update(cx, |f, _| {
                f.step = next;
                let draft = f.drafts.entry(ids[next].clone()).or_default();
                draft.detail_requested = true;
                draft.focus_pending = true;
                f.view
            });
            persist(form, cx);
            cx.notify(view);
        }
        Some((EnterAction::Send, _)) => send(form, cx),
        None => {}
    }
}

/// The Send button. While a field records, the recording is stopped and
/// transcribed first; the editor's Submit then sends.
fn press_send(form: &Entity<AskUserForm>, cx: &mut App) {
    let recording = form
        .read(cx)
        .editors()
        .find(|e| e.read(cx).is_recording())
        .cloned();
    let Some(editor) = recording else {
        return send(form, cx);
    };
    let view = form.update(cx, |f, _| {
        f.transcribing_for_send = true;
        f.view
    });
    editor.update(cx, |e, cx| e.request_submit(cx));
    cx.notify(view);
}

/// Send, by the button or Enter on the last question, through the gate.
fn send(form: &Entity<AskUserForm>, cx: &mut App) {
    let (tool_call_id, answers, view) = {
        let f = form.read(cx);
        if !f.pending || f.submitting.is_some() {
            return;
        }
        (f.tool_call_id.clone(), f.answers(cx), f.view)
    };
    let decision = form.update(cx, |f, _| {
        let now = f.now_ms();
        let decision = f.gate.press(answers.len(), f.question_ids.len(), now);
        f.focus_send_pending = decision == SendDecision::Confirm;
        decision
    });
    match decision {
        SendDecision::None => return,
        SendDecision::Confirm => {
            cx.notify(view);
            // The confirm state ends by itself; repaint when it does.
            cx.spawn(async move |cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(CONFIRM_TIMEOUT_MS))
                    .await;
                cx.update(|cx| cx.notify(view));
            })
            .detach();
            return;
        }
        SendDecision::Send => {}
    }
    let payload: Map<String, Value> = answers
        .iter()
        .map(|(id, answer)| (id.clone(), answer.to_value()))
        .collect();
    form.update(cx, |f, _| {
        f.submitting = Some(Submitting::Answer);
        f.error = None;
    });
    cx.notify(view);
    let form = form.downgrade();
    let saved_id = tool_call_id.clone();
    submit(
        tool_call_id,
        serde_json::json!({ "kind": "user_input", "answers": payload }),
        view,
        cx,
        move |result, cx| {
            if result.is_ok() {
                forget(&saved_id, cx);
            }
            form.update(cx, |f, _| {
                f.submitting = None;
                match result {
                    Ok(_) => {
                        f.resolution =
                            Some(LocalResolution::Answered(answers.into_iter().collect()))
                    }
                    Err(e) => {
                        f.error = Some(if e.trim().is_empty() {
                            "Could not send the answers.".into()
                        } else {
                            e
                        })
                    }
                }
            })
            .ok();
        },
    );
}

fn dismiss(form: &Entity<AskUserForm>, how: Dismissal, cx: &mut App) {
    let (tool_call_id, view) = {
        let f = form.read(cx);
        if !f.pending || f.submitting.is_some() {
            return;
        }
        (f.tool_call_id.clone(), f.view)
    };
    form.update(cx, |f, _| {
        f.submitting = Some(Submitting::Dismiss(how));
        f.error = None;
    });
    cx.notify(view);
    let form = form.downgrade();
    let saved_id = tool_call_id.clone();
    submit(
        tool_call_id,
        how.resolution(),
        view,
        cx,
        move |result, cx| {
            if result.is_ok() {
                forget(&saved_id, cx);
            }
            form.update(cx, |f, _| {
                f.submitting = None;
                match result {
                    Ok(_) => f.resolution = Some(LocalResolution::Dismissed),
                    Err(e) => {
                        f.error = Some(if e.trim().is_empty() {
                            "Could not dismiss the question.".into()
                        } else {
                            e
                        })
                    }
                }
            })
            .ok();
        },
    );
}

/// Picks or unpicks an option; for a single question an option with no
/// typed text is the answer and sends at once.
fn pick(form: &Entity<AskUserForm>, question_id: &str, label: &str, single: bool, cx: &mut App) {
    let (view, next) = form.update(cx, |f, _| {
        let draft = f.drafts.entry(question_id.to_string()).or_default();
        let next = (draft.option.as_deref() != Some(label)).then(|| label.to_string());
        draft.option = next.clone();
        f.gate.reset();
        (f.view, next)
    });
    persist(form, cx);
    cx.notify(view);
    let text_empty = form.read(cx).draft(question_id, cx).text.trim().is_empty();
    if next.is_some() && single && text_empty {
        send(form, cx);
    }
}

/// Parsed Markdown of the card's question texts, kept while it renders.
#[derive(Default)]
struct Docs(HashMap<String, MarkdownDoc>);

fn markdown(docs: &Entity<Docs>, key: String, text: &str, cx: &mut App) -> AnyElement {
    docs.update(cx, |docs, _| match docs.0.get_mut(&key) {
        Some(doc) => {
            doc.update(text, false);
        }
        None => {
            docs.0.insert(key.clone(), MarkdownDoc::new(text, false));
        }
    });
    slots::markdown(&docs.read(cx).0[&key], cx)
}

/// The questions the card shows and whether the call was dismissed.
fn questions_of(row: &ToolRow) -> (Vec<AskQuestion>, bool) {
    if row.status == ToolStatus::Drafting {
        return (draft_questions(&arg_source(row)), false);
    }
    let view = ask_user_view(&raw_args(row), &row.result_preview);
    (view.questions, view.dismissed)
}

/// `below`: the answer panel asks the questions, the card only lists them.
pub(super) fn render(
    row: &ToolRow,
    id: &str,
    conversation_id: &str,
    below: bool,
    view: EntityId,
    window: &mut Window,
    cx: &mut App,
) -> AskUserParts {
    let (mut questions, recorded_dismissed) = questions_of(row);
    let open_request = row
        .interaction
        .as_ref()
        .filter(|_| row.status == ToolStatus::AwaitingInput)
        .and_then(questions_from_interaction);

    // A form exists only for a call the daemon knows that is not settled.
    let form = match &row.record_id {
        Some(tool_call_id) if !row.status.is_settled() => {
            Some(form_for(tool_call_id, conversation_id, view, cx))
        }
        Some(tool_call_id) => {
            if let Some(form) = cx.default_global::<AskUserForms>().0.remove(tool_call_id) {
                cancel_voice(&form, cx);
            }
            forget_settled(tool_call_id, cx);
            None
        }
        None => None,
    };
    let resolution = form.as_ref().and_then(|f| f.read(cx).resolution.clone());
    let pending = open_request.is_some() && resolution.is_none();
    if pending && let Some(request) = open_request {
        questions = request;
    }
    let settled = row.status.is_settled() || resolution.is_some();
    let dismissed = recorded_dismissed
        || matches!(resolution, Some(LocalResolution::Dismissed))
        || matches!(
            row.status,
            ToolStatus::Failed | ToolStatus::Denied | ToolStatus::Cancelled
        );
    let below = below && pending;
    if let Some(form) = form.as_ref().filter(|_| !below) {
        let ids: Vec<String> = questions.iter().map(|q| q.id.clone()).collect();
        form.update(cx, |f, _| {
            f.question_ids = ids;
            f.pending = pending;
            f.view = view;
        });
        if !pending {
            // Sent, dismissed or replayed: nothing may keep recording.
            cancel_voice(form, cx);
        }
    }
    let (busy, error) = form.as_ref().map_or((None, None), |f| {
        let f = f.read(cx);
        (f.submitting, f.error.clone())
    });

    let docs = window.use_keyed_state(
        ElementId::Name(format!("ask-docs:{id}").into()),
        cx,
        |_, _| Docs::default(),
    );
    let total = questions.len();
    let mut answered_count = 0;
    let mut sections = Vec::new();
    for (index, question) in questions.iter().enumerate() {
        let local = match &resolution {
            Some(LocalResolution::Answered(answers)) => answers.get(&question.id),
            _ => None,
        };
        let answer = question.answer.as_ref().or(local).cloned();
        if answer.is_some() && !question.skipped {
            answered_count += 1;
        }
        let phase = question_phase(pending && !below, settled, dismissed, answer.as_ref());
        sections.push(question_section(
            &QuestionInput {
                card: id,
                question,
                index,
                total,
                phase,
                answer: answer.as_ref(),
                busy: busy.is_some(),
                form: form.as_ref(),
                docs: &docs,
                panel: false,
            },
            window,
            cx,
        ));
    }
    if let Some(error) = error.filter(|_| !below) {
        sections.push(error_section(error, cx));
    }

    let actions = match (&form, pending) {
        (Some(form), true) if !below => {
            Some(footer_actions(form, id, total, busy, None, window, cx))
        }
        _ => None,
    };
    let answered = (total > 1 && row.status == ToolStatus::Completed).then(|| {
        (
            SharedString::from(format!("{answered_count}/{total} answered")),
            answered_count == total,
        )
    });
    AskUserParts {
        sections,
        actions,
        dismissed,
        answered,
    }
}

/// The question the answer panel shows, one at a time.
pub(super) fn panel(
    row: &ToolRow,
    id: &str,
    conversation_id: &str,
    view: EntityId,
    window: &mut Window,
    cx: &mut App,
) -> Option<Waiting> {
    let questions = row
        .interaction
        .as_ref()
        .and_then(questions_from_interaction)?;
    let form = form_for(row.record_id.as_ref()?, conversation_id, view, cx);
    let total = questions.len();
    let (step, busy, error) = form.update(cx, |f, _| {
        f.question_ids = questions.iter().map(|q| q.id.clone()).collect();
        // Sent from here: its result is on the way.
        f.pending = f.resolution.is_none();
        f.view = view;
        // Taking the focus would open the keyboard.
        f.focused = true;
        f.step = f.step.min(total.saturating_sub(1));
        let sent = (!f.pending).then_some(Submitting::Answer);
        (f.step, f.submitting.or(sent), f.error.clone())
    });
    let docs = window.use_keyed_state(
        ElementId::Name(format!("ask-docs:{id}").into()),
        cx,
        |_, _| Docs::default(),
    );
    let mut sections = vec![question_section(
        &QuestionInput {
            card: id,
            question: questions.get(step)?,
            index: 0,
            total: 1,
            phase: AskPhase::Waiting,
            answer: None,
            busy: busy.is_some(),
            form: Some(&form),
            docs: &docs,
            panel: true,
        },
        window,
        cx,
    )];
    sections.extend(error.map(|error| error_section(error, cx)));
    let title = if total > 1 {
        format!("Question {} of {total}", step + 1)
    } else {
        "Question".into()
    };
    Some(Waiting {
        icon: IconName::MessageCircleQuestion,
        title: title.into(),
        // Each question starts at its top.
        part: step,
        sections,
        actions: footer_actions(&form, id, total, busy, Some(step), window, cx),
    })
}

struct QuestionInput<'a> {
    card: &'a str,
    question: &'a AskQuestion,
    index: usize,
    total: usize,
    phase: AskPhase,
    answer: Option<&'a Answer>,
    busy: bool,
    form: Option<&'a Entity<AskUserForm>>,
    docs: &'a Entity<Docs>,
    /// In the answer panel: options as wide as the panel, and picking one
    /// does not send it yet.
    panel: bool,
}

/// The open answer field of a question, focused when it should take focus.
fn open_answer_field(
    input: &QuestionInput,
    form: &Entity<AskUserForm>,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let q = input.question;
    let placeholder = if q.options.is_empty() {
        "Answer in your own words, or speak"
    } else {
        "Add detail, answer in your own words, or speak"
    };
    let editor = answer_editor(form, &q.id, placeholder, cx)?;
    editor.update(cx, |e, cx| e.set_disabled(input.busy, cx));
    // The first question's field takes focus when the card first asks, as
    // the web's `autoFocus`; "Add detail" and "Speak" focus their own.
    let (focus_now, speak) = form.update(cx, |f, _| {
        let first = input.index == 0 && !f.focused;
        f.focused = true;
        let draft = f.drafts.get_mut(&q.id);
        let (requested, speak) = draft.map_or((false, false), |d| {
            (
                std::mem::take(&mut d.focus_pending),
                std::mem::take(&mut d.speak_pending),
            )
        });
        (first || requested, speak)
    });
    if focus_now || speak {
        let handle = editor.read(cx).focus_handle(cx);
        window.defer(cx, move |window, cx| window.focus(&handle, cx));
    }
    if speak {
        let editor = editor.clone();
        window.defer(cx, move |_, cx| {
            if !editor.read(cx).is_recording() {
                editor.update(cx, |e, cx| e.toggle_recording(cx));
            }
        });
    }
    let key = format!("{}:{}:answer", input.card, q.id);
    Some(render_answer_field(&key, &editor, !input.busy, window, cx))
}

fn question_section(input: &QuestionInput, window: &mut Window, cx: &mut App) -> AnyElement {
    let q = input.question;
    let c = cx.theme().colors.clone();
    let interactive = input.phase == AskPhase::Waiting;
    let single = input.total == 1;
    let key = |part: &str| format!("{}:{}:{part}", input.card, q.id);
    let draft = input
        .form
        .map(|f| f.read(cx).draft(&q.id, cx))
        .unwrap_or_default();
    let detail_requested = input.form.is_some_and(|f| {
        f.read(cx)
            .drafts
            .get(&q.id)
            .is_some_and(|d| d.detail_requested)
    });
    let chosen = if interactive {
        draft.option.clone()
    } else {
        input.answer.and_then(|a| a.option.clone())
    };
    let status_label = match input.phase {
        AskPhase::Skipped => Some("Skipped"),
        AskPhase::Dismissed => Some("Not answered"),
        _ => None,
    };

    // Question line: `i/N`, the question, and how it ended.
    let question_text = match &q.question {
        Some(text) => markdown(input.docs, key("question"), text, cx),
        None => bar(rems(18.), rems(0.6), cx).mt_1p5().into_any_element(),
    };
    let header = h_flex()
        .items_start()
        .gap_2()
        .min_w_0()
        .when(input.total > 1, |el| {
            el.child(
                div()
                    .flex_none()
                    .text_role(TextRole::Ui)
                    .line_height(TextRole::Body.line_height())
                    .text_color(c.text.muted)
                    .child(format!("{}/{}", input.index + 1, input.total)),
            )
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_role(TextRole::Body)
                .text_color(c.text.default)
                .child(question_text),
        )
        .when_some(status_label, |el, label| {
            el.child(
                div()
                    .flex_none()
                    .text_role(TextRole::Ui)
                    .line_height(TextRole::Body.line_height())
                    .text_color(c.text.muted)
                    .child(label),
            )
        });

    let context = q.context.as_ref().map(|text| {
        v_flex()
            .gap_0p5()
            .px_2p5()
            .py_2()
            .rounded(radius::MD)
            .border_1()
            .border_color(c.border.variant)
            .child(
                h_flex()
                    .gap_1p5()
                    .text_role(TextRole::Ui)
                    .text_color(c.text.muted)
                    .child(
                        Icon::new(IconName::Info)
                            .size(IconSize::Small)
                            .color(TextColor::Muted),
                    )
                    .child("Context"),
            )
            .child(
                div()
                    .min_w_0()
                    .text_role(TextRole::Ui)
                    .text_color(c.text.muted)
                    .child(markdown(input.docs, key("context"), text, cx)),
            )
    });

    let recommendation = q.recommendation.as_ref().map(|text| {
        h_flex()
            .items_start()
            .gap_1p5()
            .min_w_0()
            .text_role(TextRole::Ui)
            .text_color(c.text.muted)
            .child(
                div()
                    .flex_none()
                    .h(TextRole::Ui.line_height())
                    .flex()
                    .items_center()
                    .child(
                        Icon::new(IconName::Lightbulb)
                            .size(IconSize::Small)
                            .color(Tone::Info),
                    ),
            )
            .child(div().flex_1().min_w_0().child(
                gpui::StyledText::new(format!("Recommendation · {text}")).with_highlights([(
                    0.."Recommendation".len(),
                    gpui::HighlightStyle {
                        color: Some(c.text.default),
                        ..Default::default()
                    },
                )]),
            ))
    });

    let options = (!q.options.is_empty()).then(|| {
        h_flex()
            .id(ElementId::Name(key("options").into()))
            .role(gpui::Role::Group)
            .aria_label("Options")
            .flex_wrap()
            .gap_1p5()
            .when(input.panel, |el| {
                el.flex_col().flex_nowrap().items_stretch()
            })
            .children(q.options.iter().enumerate().map(|(ix, option)| {
                option_button(
                    input,
                    ix,
                    option,
                    chosen.as_deref(),
                    interactive,
                    single,
                    cx,
                )
            }))
    });

    let composer_open =
        q.options.is_empty() || single || detail_requested || !draft.text.is_empty();
    let answer_area: Option<AnyElement> = match (interactive, input.form) {
        (true, Some(form)) if composer_open => open_answer_field(input, form, window, cx),
        (true, Some(form)) => {
            let form = form.clone();
            let question_id = q.id.clone();
            let detail_form = form.clone();
            let detail_id = q.id.clone();
            let speak = h_flex()
                .gap_2()
                .child(div().text_color(c.text.muted).child("or"))
                .child(
                    detail_link(key("speak"), "Speak", c.text.accent)
                        .on_click(move |_, _, cx| start_speaking(&form, &question_id, cx)),
                );
            Some(
                h_flex()
                    .gap_2()
                    .text_role(TextRole::Ui)
                    .child(
                        detail_link(key("detail"), "Add detail", c.text.accent)
                            .on_click(move |_, _, cx| open_detail(&detail_form, &detail_id, cx)),
                    )
                    .child(speak)
                    .into_any_element(),
            )
        }
        _ => None,
    };

    let settled_text = (input.phase == AskPhase::Answered)
        .then(|| input.answer.and_then(|a| a.text.clone()))
        .flatten()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .map(|text| {
            div()
                .min_w_0()
                .border_l_2()
                .border_color(c.brand.border)
                .pl_2()
                .text_role(TextRole::Body)
                .text_color(c.text.default)
                .child(markdown(input.docs, key("answer"), &text, cx))
        });

    v_flex()
        .id(ElementId::Name(key("question-section").into()))
        .w_full()
        .min_w_0()
        .gap_2()
        .map(|el| match input.panel {
            true => el.px_2p5().py_3().gap_3(),
            false => el.px_3().py_2p5(),
        })
        .when(status_label.is_some(), |el| el.opacity(0.7))
        .child(header)
        .children(context)
        .children(recommendation)
        .children(options)
        .children(answer_area)
        .children(settled_text)
        .into_any_element()
}

fn option_button(
    input: &QuestionInput,
    ix: usize,
    option: &super::presentation::interactive::AskOption,
    chosen: Option<&str>,
    interactive: bool,
    single: bool,
    cx: &App,
) -> AnyElement {
    let c = cx.theme().colors.clone();
    let settled = !interactive;
    let sends = single && !input.panel;
    let is_chosen = option.label.is_some() && option.label.as_deref() == chosen;
    let enabled = interactive && !input.busy && option.label.is_some();
    let border = if is_chosen {
        if settled {
            c.success.border
        } else {
            c.brand.border
        }
    } else {
        c.border.default
    };
    let fg = if is_chosen && settled {
        c.success.fg
    } else {
        c.text.default
    };
    let hover_border = c.brand.border;
    let recommended = || div().text_color(c.info.fg).child("Recommended");
    let label = option.label.clone();
    let name: SharedString = label.clone().unwrap_or_else(|| "Option".into()).into();
    let mut el = div()
        .id(ElementId::Name(
            format!("{}:{}:option:{ix}", input.card, input.question.id).into(),
        ))
        .role(gpui::Role::Button)
        .aria_label(name)
        .aria_toggled(if is_chosen {
            gpui::Toggled::True
        } else {
            gpui::Toggled::False
        })
        .flex()
        .flex_wrap()
        .items_baseline()
        .gap_x_1p5()
        .max_w_full()
        .min_w_0()
        .px_2()
        .py_1()
        .rounded(radius::SM)
        .border_1()
        .border_color(border)
        .bg(c.surface.editor)
        .text_role(TextRole::Ui)
        .text_color(fg)
        .when(input.panel, |el| {
            el.w_full()
                .min_h(phone::TOUCH_TARGET)
                .px_3()
                .py_2p5()
                .rounded(radius::MD)
                .content_center()
                .when(is_chosen, |el| el.bg(c.brand.background))
        })
        .when(settled && !is_chosen, |el| el.opacity(0.5))
        .when(is_chosen, |el| {
            el.child(
                div().flex_none().self_center().child(
                    Icon::new(IconName::Check)
                        .size(IconSize::XSmall)
                        .color(if settled { Tone::Success } else { Tone::Brand }),
                ),
            )
        })
        .child(match &option.label {
            Some(label) => div()
                .font_weight(FontWeight::NORMAL)
                .child(label.clone())
                .into_any_element(),
            None => bar(rems(5.), rems(0.6), cx)
                .self_center()
                .into_any_element(),
        })
        .when(option.recommended && input.panel, |el| {
            el.child(recommended())
        })
        .when_some(option.description.clone(), |el, description| {
            // Shrinks and wraps inside the option rather than pushing it
            // past the card's edge.
            el.child(
                div()
                    .min_w_0()
                    .flex_shrink(1.)
                    // On a line of its own, under the label.
                    .when(input.panel, |el| el.w_full())
                    .text_color(c.text.muted)
                    .child(description),
            )
        })
        .when(option.recommended && !input.panel, |el| {
            el.child(recommended())
        });
    if enabled && let (Some(form), Some(label)) = (input.form, label) {
        let form = form.clone();
        let question_id = input.question.id.clone();
        let focus = c.border.focused;
        el = el
            .tab_index(0)
            .cursor_pointer()
            .hover(move |st| st.border_color(hover_border))
            .focus_visible(move |st| st.border_color(focus))
            .on_click(move |_, _, cx| pick(&form, &question_id, &label, sends, cx));
    }
    el.into_any_element()
}

/// A text link of a collapsed option question ("Add detail", "Speak").
fn detail_link(id: String, label: &'static str, color: gpui::Hsla) -> gpui::Stateful<gpui::Div> {
    div()
        .id(ElementId::Name(id.into()))
        .role(gpui::Role::Button)
        .aria_label(label)
        .tab_index(0)
        .cursor_pointer()
        .text_color(color)
        .hover(|st| st.opacity(0.8))
        .child(label)
}

/// "Add detail": opens the answer field and focuses it.
fn open_detail(form: &Entity<AskUserForm>, question_id: &str, cx: &mut App) {
    let view = form.update(cx, |f, _| {
        let draft = f.drafts.entry(question_id.to_string()).or_default();
        draft.detail_requested = true;
        draft.focus_pending = true;
        f.view
    });
    persist(form, cx);
    cx.notify(view);
}

/// "Speak": opens the field, focuses it and starts recording into it.
fn start_speaking(form: &Entity<AskUserForm>, question_id: &str, cx: &mut App) {
    form.update(cx, |f, _| {
        f.drafts
            .entry(question_id.to_string())
            .or_default()
            .speak_pending = true;
    });
    open_detail(form, question_id, cx);
}

/// The answer field's frame around its editor, in the composer's body text
/// size, with the mic button at the bottom right. The only place that renders
/// the field; it is also the drop target for references.
fn render_answer_field(
    key: &str,
    editor: &Entity<PromptEditor>,
    mic_enabled: bool,
    window: &Window,
    cx: &mut App,
) -> AnyElement {
    let c = cx.theme().colors.clone();
    let focused = editor
        .read(cx)
        .focus_handle(cx)
        .contains_focused(window, cx);
    let mic = editor.update(cx, |e, cx| {
        e.render_mic("ask-mic", ControlSize::Small, mic_enabled, cx)
    });
    let frame = div()
        .id(ElementId::Name(key.to_string().into()))
        .relative()
        .w_full()
        .rounded(radius::MD)
        .border_1()
        .border_color(if focused {
            c.border.focused
        } else {
            c.border.input
        })
        .bg(c.surface.well)
        .child(editor.clone())
        .child(div().absolute().right_1().bottom_1().child(mic));
    PromptEditor::with_drops(frame, editor, cx).into_any_element()
}

const CONTINUE_LABEL: &str = "Dismiss and continue";

fn footer_actions(
    form: &Entity<AskUserForm>,
    id: &str,
    total: usize,
    busy: Option<Submitting>,
    // The question on screen, when they are shown one at a time.
    step: Option<usize>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let answered = form.read(cx).answers(cx).len();
    let c = cx.theme().colors.clone();
    // Leaving the Send button ends the confirm state.
    form.update(cx, |f, cx| {
        if !f.blur_watched {
            f.blur_watched = true;
            let sub = cx.on_blur(&f.send_focus.clone(), window, |f, _, cx| {
                if f.gate.confirming(f.now_ms()) {
                    f.gate.reset();
                    let view = f.view;
                    cx.defer(move |cx| cx.notify(view));
                }
            });
            f._subscriptions.push(sub);
        }
    });
    // Send waits for a transcript only while an editor still works on one.
    form.update(cx, |f, cx| {
        if f.transcribing_for_send && !f.voice_active(cx) {
            f.transcribing_for_send = false;
        }
    });
    let (confirming, transcribing, voice_active, send_focus, focus_send) = {
        let f = form.read(cx);
        (
            f.confirming(),
            f.transcribing_for_send,
            f.voice_active(cx),
            f.send_focus.clone(),
            f.focus_send_pending,
        )
    };
    if focus_send {
        form.update(cx, |f, _| f.focus_send_pending = false);
        let handle = send_focus.clone();
        window.defer(cx, move |window, cx| window.focus(&handle, cx));
    }
    let disabled = busy.is_some();
    let sending = busy == Some(Submitting::Answer) || transcribing;
    let on_dismiss = |how: Dismissal| {
        let form = form.clone();
        move |cx: &mut App| dismiss(&form, how, cx)
    };
    let send_form = form.clone();
    let send_disabled = send_disabled(disabled || transcribing, answered, voice_active);
    let icon = |busy: bool, icon: IconName, color: gpui::Hsla| {
        if busy {
            Spinner::new()
                .size(IconSize::Small)
                .color(color)
                .into_any_element()
        } else {
            Icon::new(icon)
                .size(IconSize::Small)
                .color(color)
                .into_any_element()
        }
    };
    let send_fg = if send_disabled {
        c.text.disabled
    } else if confirming {
        c.success.fg
    } else {
        c.solid.on_accent
    };
    let dismiss_fg = if disabled {
        c.text.disabled
    } else {
        c.text.default
    };
    let send_label = send_label(total, answered, confirming, sending, transcribing);
    let go = |to: usize| {
        let form = form.clone();
        move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
            let view = form.update(cx, |f, _| {
                f.step = to;
                f.view
            });
            cx.notify(view);
        }
    };
    let touch = phone::touch_sizes();
    let dismissing = busy == Some(Submitting::Dismiss(Dismissal::Stop));
    let continuing = busy == Some(Submitting::Dismiss(Dismissal::Continue));
    let dismiss_label = if dismissing || (touch && continuing) {
        "Dismissing…"
    } else {
        "Dismiss"
    };
    let stop = on_dismiss(Dismissal::Stop);
    let go_on = on_dismiss(Dismissal::Continue);
    let back = step.filter(|step| *step > 0);
    let dismiss_button = match back {
        Some(step) => Button::new(ElementId::Name(format!("ask-back:{id}").into()), "Back")
            .style(ButtonStyle::Outlined)
            .when(touch, |b| b.size(ControlSize::Large).full_width())
            .disabled(disabled)
            .on_click(go(step - 1))
            .into_any_element(),
        // Three buttons do not fit a phone.
        None if touch => SplitButton::new(
            ElementId::Name(format!("ask-dismiss:{id}").into()),
            dismiss_label,
            "Dismiss options",
        )
        .icon(IconName::X)
        .style(ButtonStyle::Outlined)
        .size(ControlSize::Large)
        .busy(dismissing || continuing)
        .disabled(disabled)
        .on_click(move |_, _, cx| stop(cx))
        .menu(vec![MenuEntry::item(CONTINUE_LABEL, move |_, cx| {
            go_on(cx)
        })])
        .into_any_element(),
        None => h_flex()
            .gap_2()
            .child(
                ButtonLike::new(
                    ElementId::Name(format!("ask-dismiss:{id}").into()),
                    "Dismiss",
                )
                .style(ButtonStyle::Outlined)
                .disabled(disabled)
                .tooltip("Stop the agent and wait for your next message", None)
                .on_click(move |_, _, cx| stop(cx))
                .child(icon(dismissing, IconName::X, dismiss_fg))
                .child(div().child(dismiss_label)),
            )
            .child(
                ButtonLike::new(
                    ElementId::Name(format!("ask-continue:{id}").into()),
                    CONTINUE_LABEL,
                )
                .style(ButtonStyle::Outlined)
                .disabled(disabled)
                .tooltip("Let the agent go on without your answers", None)
                .on_click(move |_, _, cx| go_on(cx))
                .child(icon(continuing, IconName::ArrowRight, dismiss_fg))
                .child(div().child(if continuing {
                    "Dismissing…"
                } else {
                    CONTINUE_LABEL
                })),
            )
            .into_any_element(),
    };
    let send_button = match step.filter(|step| step + 1 < total) {
        Some(step) => Button::new(ElementId::Name(format!("ask-next:{id}").into()), "Next")
            .style(ButtonStyle::Solid)
            .when(touch, |b| b.size(ControlSize::Large).full_width())
            .disabled(disabled)
            .on_click(go(step + 1))
            .into_any_element(),
        None => ButtonLike::new(
            ElementId::Name(format!("ask-send:{id}").into()),
            send_label.clone(),
        )
        .style(if confirming {
            ButtonStyle::Tinted(Tone::Success)
        } else {
            ButtonStyle::Solid
        })
        .disabled(send_disabled)
        .when(touch, |b| {
            b.size(ControlSize::Large).full_width().center_content()
        })
        .track_focus(&send_focus)
        .on_click(move |_, _, cx| press_send(&send_form, cx))
        .child(icon(
            sending,
            if confirming {
                IconName::Check
            } else {
                IconName::Send
            },
            send_fg,
        ))
        .child(div().font_weight(FontWeight::MEDIUM).child(send_label))
        .into_any_element(),
    };
    let place = |button: AnyElement, grow: bool| div().when(grow, |el| el.flex_1()).child(button);
    h_flex()
        .when(touch, |el| el.w_full())
        .gap_2()
        .child(place(dismiss_button, touch && back.is_some()))
        .child(place(send_button, touch))
        .into_any_element()
}
