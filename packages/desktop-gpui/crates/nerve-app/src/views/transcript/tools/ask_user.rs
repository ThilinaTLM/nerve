//! The ask_user card body (`AskUserToolView`, `AskUserQuestion` and
//! `AskUserActions` on the web): one sheet section per question, the same
//! section from the first streamed byte to the recorded answer. Options stay
//! and the choice is marked; the answer field is the only transient control.
//! Send and Dismiss sit in the card footer while the question waits.
//!
//! Answers in progress live in [`AskUserForms`], keyed by the daemon's tool
//! call id, so a card that scrolls away keeps what was typed. A form is
//! dropped once the call settles.

use std::collections::HashMap;

use gpui::{
    AnyElement, App, AppContext, ElementId, Entity, EntityId, FontWeight, Global,
    InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder, rems,
};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;
use serde_json::{Map, Value};

use super::approval::submit;
use super::card::error_section;
use super::presentation::interactive::{
    Answer, AnswerDraft, AskPhase, AskQuestion, arg_source, ask_user_view, draft_questions,
    project_answers, question_phase, questions_from_interaction,
};
use super::presentation::view::raw_args;
use super::skeleton::bar;
use crate::markdown::MarkdownDoc;
use crate::transcript::rows::{ToolRow, ToolStatus};

/// What the card shows for an ask_user call.
pub(super) struct AskUserParts {
    pub sections: Vec<AnyElement>,
    /// Dismiss and Send, while the question waits.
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
    Dismiss,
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
    editor: Option<Entity<TextArea>>,
    /// "Add detail" opened the answer field of an option question.
    detail_requested: bool,
    /// The field opened by "Add detail" takes focus on its next render.
    focus_pending: bool,
}

/// One waiting call's answers in progress.
struct AskUserForm {
    tool_call_id: String,
    /// The questions as last rendered, in order.
    question_ids: Vec<String>,
    pending: bool,
    drafts: HashMap<String, QuestionDraft>,
    submitting: Option<Submitting>,
    error: Option<String>,
    resolution: Option<LocalResolution>,
    /// The transcript view, re-rendered when the form changes.
    view: EntityId,
    /// The first answer field took focus once.
    focused: bool,
    _subscriptions: Vec<Subscription>,
}

impl AskUserForm {
    fn draft(&self, id: &str, cx: &App) -> AnswerDraft {
        let draft = self.drafts.get(id);
        AnswerDraft {
            option: draft.and_then(|d| d.option.clone()),
            text: draft
                .and_then(|d| d.editor.as_ref())
                .map(|e| e.read(cx).text().to_string())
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

fn form_for(tool_call_id: &str, view: EntityId, cx: &mut App) -> Entity<AskUserForm> {
    if let Some(form) = cx
        .default_global::<AskUserForms>()
        .0
        .get(tool_call_id)
        .cloned()
    {
        return form;
    }
    let form = cx.new(|_| AskUserForm {
        tool_call_id: tool_call_id.to_string(),
        question_ids: Vec::new(),
        pending: false,
        drafts: HashMap::new(),
        submitting: None,
        error: None,
        resolution: None,
        view,
        focused: false,
        _subscriptions: Vec::new(),
    });
    cx.default_global::<AskUserForms>()
        .0
        .insert(tool_call_id.to_string(), form.clone());
    form
}

/// The answer field of a question, created on first use.
fn editor_for(
    form: &Entity<AskUserForm>,
    question_id: &str,
    placeholder: &'static str,
    cx: &mut App,
) -> Entity<TextArea> {
    if let Some(editor) = form
        .read(cx)
        .drafts
        .get(question_id)
        .and_then(|d| d.editor.clone())
    {
        return editor;
    }
    let editor = cx.new(|cx| {
        TextArea::new(cx)
            .placeholder(placeholder)
            .submit_on_enter(true)
    });
    let changed = {
        let form = form.downgrade();
        cx.subscribe(&editor, move |_, event: &TextAreaEvent, cx| {
            let Some(form) = form.upgrade() else {
                return;
            };
            match event {
                TextAreaEvent::Changed => {
                    let view = form.read(cx).view;
                    cx.notify(view);
                }
                TextAreaEvent::Submit => send(&form, cx),
                _ => {}
            }
        })
    };
    form.update(cx, |form, _| {
        form.drafts
            .entry(question_id.to_string())
            .or_default()
            .editor = Some(editor.clone());
        form._subscriptions.push(changed);
    });
    editor
}

fn send(form: &Entity<AskUserForm>, cx: &mut App) {
    let (tool_call_id, answers, view) = {
        let f = form.read(cx);
        if !f.pending || f.submitting.is_some() {
            return;
        }
        (f.tool_call_id.clone(), f.answers(cx), f.view)
    };
    if answers.is_empty() {
        return;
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
    submit(
        tool_call_id,
        serde_json::json!({ "kind": "user_input", "answers": payload }),
        view,
        cx,
        move |result, cx| {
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

fn dismiss(form: &Entity<AskUserForm>, cx: &mut App) {
    let (tool_call_id, view) = {
        let f = form.read(cx);
        if !f.pending || f.submitting.is_some() {
            return;
        }
        (f.tool_call_id.clone(), f.view)
    };
    form.update(cx, |f, _| {
        f.submitting = Some(Submitting::Dismiss);
        f.error = None;
    });
    cx.notify(view);
    let form = form.downgrade();
    submit(
        tool_call_id,
        serde_json::json!({ "kind": "user_input", "answers": {}, "dismissed": true }),
        view,
        cx,
        move |result, cx| {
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
        (f.view, next)
    });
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
    docs.read(cx).0[&key].render(cx)
}

/// The questions the card shows and whether the call was dismissed.
fn questions_of(row: &ToolRow) -> (Vec<AskQuestion>, bool) {
    if row.status == ToolStatus::Drafting {
        return (draft_questions(&arg_source(row)), false);
    }
    let view = ask_user_view(&raw_args(row), &row.result_preview);
    (view.questions, view.dismissed)
}

pub(super) fn render(
    row: &ToolRow,
    id: &str,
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
        Some(tool_call_id) if !row.status.is_settled() => Some(form_for(tool_call_id, view, cx)),
        Some(tool_call_id) => {
            cx.default_global::<AskUserForms>().0.remove(tool_call_id);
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
    if let Some(form) = &form {
        let ids: Vec<String> = questions.iter().map(|q| q.id.clone()).collect();
        form.update(cx, |f, _| {
            f.question_ids = ids;
            f.pending = pending;
            f.view = view;
        });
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
        let phase = question_phase(pending, settled, dismissed, answer.as_ref());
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
            },
            window,
            cx,
        ));
    }
    if let Some(error) = error {
        sections.push(error_section(error, cx));
    }

    let actions = match (&form, pending) {
        (Some(form), true) => Some(footer_actions(form, id, total, busy, cx)),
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
        (true, Some(form)) if composer_open => {
            let placeholder = if q.options.is_empty() {
                "Answer in your own words"
            } else {
                "Add detail or answer in your own words"
            };
            let editor = editor_for(form, &q.id, placeholder, cx);
            editor.update(cx, |e, cx| e.set_disabled(input.busy, cx));
            // The first question's field takes focus when the card first
            // asks, as the web's `autoFocus`; "Add detail" focuses its own.
            let focus_now = form.update(cx, |f, _| {
                let first = input.index == 0 && !f.focused;
                f.focused = true;
                let requested = f
                    .drafts
                    .get_mut(&q.id)
                    .is_some_and(|d| std::mem::take(&mut d.focus_pending));
                first || requested
            });
            if focus_now {
                let handle = editor.read(cx).focus_handle_ref().clone();
                window.defer(cx, move |window, cx| window.focus(&handle, cx));
            }
            // The transcript focuses itself on mouse down after the field
            // has; stop it here so a click leaves the caret in the field.
            // A click on the empty lines below the text focuses it too.
            let handle = editor.read(cx).focus_handle_ref().clone();
            Some(
                div()
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        if !handle.is_focused(window) {
                            window.focus(&handle, cx);
                        }
                        cx.stop_propagation();
                    })
                    .child(TextInput::new(&editor).min_lines(3.).max_lines(8.))
                    .into_any_element(),
            )
        }
        (true, Some(form)) => {
            let form = form.clone();
            let question_id = q.id.clone();
            Some(
                h_flex()
                    .child(
                        ButtonLike::new(ElementId::Name(key("detail").into()), "Add detail")
                            .size(ControlSize::Small)
                            .on_click(move |_, _, cx| {
                                let view = form.update(cx, |f, _| {
                                    let draft = f.drafts.entry(question_id.clone()).or_default();
                                    draft.detail_requested = true;
                                    draft.focus_pending = true;
                                    f.view
                                });
                                cx.notify(view);
                            })
                            .child(
                                div()
                                    .text_color(cx.theme().colors.text.accent)
                                    .child("Add detail"),
                            ),
                    )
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
        .px_3()
        .py_2p5()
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
        .when_some(option.description.clone(), |el, description| {
            // Shrinks and wraps inside the option rather than pushing it
            // past the card's edge.
            el.child(
                div()
                    .min_w_0()
                    .flex_shrink(1.)
                    .text_color(c.text.muted)
                    .child(description),
            )
        })
        .when(option.recommended, |el| {
            el.child(div().text_color(c.info.fg).child("Recommended"))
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
            .on_click(move |_, _, cx| pick(&form, &question_id, &label, single, cx));
    }
    el.into_any_element()
}

fn footer_actions(
    form: &Entity<AskUserForm>,
    id: &str,
    total: usize,
    busy: Option<Submitting>,
    cx: &App,
) -> AnyElement {
    let answered = form.read(cx).answers(cx).len();
    let c = cx.theme().colors.clone();
    let disabled = busy.is_some();
    let dismiss_form = form.clone();
    let send_form = form.clone();
    let send_disabled = disabled || answered == 0;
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
    } else {
        c.solid.on_accent
    };
    let dismiss_fg = if disabled {
        c.text.disabled
    } else {
        c.text.default
    };
    let send_label = if busy == Some(Submitting::Answer) {
        "Sending…".to_string()
    } else if total > 1 {
        format!("Send {answered}/{total}")
    } else {
        "Send".to_string()
    };
    h_flex()
        .gap_2()
        .child(
            ButtonLike::new(
                ElementId::Name(format!("ask-dismiss:{id}").into()),
                "Dismiss",
            )
            .style(ButtonStyle::Outlined)
            .disabled(disabled)
            .on_click(move |_, _, cx| dismiss(&dismiss_form, cx))
            .child(icon(
                busy == Some(Submitting::Dismiss),
                IconName::X,
                dismiss_fg,
            ))
            .child(div().child(if busy == Some(Submitting::Dismiss) {
                "Dismissing…"
            } else {
                "Dismiss"
            })),
        )
        .child(
            ButtonLike::new(
                ElementId::Name(format!("ask-send:{id}").into()),
                send_label.clone(),
            )
            .style(ButtonStyle::Solid)
            .disabled(send_disabled)
            .on_click(move |_, _, cx| send(&send_form, cx))
            .child(icon(
                busy == Some(Submitting::Answer),
                IconName::Send,
                send_fg,
            ))
            .child(div().font_weight(FontWeight::MEDIUM).child(send_label)),
        )
        .into_any_element()
}
