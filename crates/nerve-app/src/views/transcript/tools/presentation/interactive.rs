//! What the interactive tool views show, as data: ask_user questions and
//! answers (`tool-call/ask-user-state.ts`), plan reviews
//! (`PlanPresentToolView.svelte`, `plan-mode-preview.ts`), sub-agent entity
//! rows (`subagent-result-parser.ts`, `subagent-entities.ts`,
//! `subagent-live.ts`, `subagent-presentation.ts`) and approval choices
//! (`ApprovalPrompt.svelte`). Pure, so the ported web test cases run here.

use std::collections::HashMap;

use nerve_client::contracts::ToolCallInteraction;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::args::ArgSource;
use super::chips::{Chip, Tone, format_duration, plural_s};
use super::result::{as_record, parse_tool_result, result_output_text};
use super::view::raw_args;
use crate::transcript::rows::{ToolRow, ToolStatus};

/// A non-empty string field.
fn text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn record(value: Option<&Value>) -> Map<String, Value> {
    match value {
        Some(Value::Object(map)) => map.clone(),
        _ => Map::new(),
    }
}

/// The call's arguments from every source (exact, streamed, preview).
pub fn arg_source(row: &ToolRow) -> ArgSource {
    ArgSource::new(None, row.partial_args.as_deref(), &raw_args(row))
}

/// The call has not reached a terminal state (`committed`, `running` or
/// `waiting` on the web).
pub fn in_flight(status: ToolStatus) -> bool {
    !status.is_settled()
}

// --- ask_user ---------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AskOption {
    /// `None` while the option streams in (a skeleton).
    pub label: Option<String>,
    pub description: Option<String>,
    pub recommended: bool,
}

/// A recorded or typed answer (`UserInputAnswer`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    pub option: Option<String>,
    pub text: Option<String>,
}

impl Answer {
    pub fn is_given(&self) -> bool {
        self.option.as_deref().is_some_and(|o| !o.is_empty())
            || self.text.as_deref().is_some_and(|t| !t.is_empty())
    }

    fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::String(text) => Some(Self {
                option: None,
                text: Some(text.clone()),
            }),
            Value::Object(map) => Some(Self {
                option: text(map.get("option")),
                text: text(map.get("text")),
            }),
            _ => None,
        }
    }

    /// The JSON the daemon takes (`{ option?, text? }`).
    pub fn to_value(&self) -> Value {
        let mut map = Map::new();
        if let Some(option) = &self.option {
            map.insert("option".into(), Value::String(option.clone()));
        }
        if let Some(text) = &self.text {
            map.insert("text".into(), Value::String(text.clone()));
        }
        Value::Object(map)
    }
}

/// One ask_user question; fields are `None` only while arguments stream.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AskQuestion {
    pub id: String,
    pub question: Option<String>,
    pub context: Option<String>,
    pub recommendation: Option<String>,
    pub options: Vec<AskOption>,
    pub answer: Option<Answer>,
    pub skipped: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AskUserView {
    pub questions: Vec<AskQuestion>,
    /// The whole call was dismissed; unanswered questions read "Not answered".
    pub dismissed: bool,
}

fn options_of(item: &Map<String, Value>) -> Vec<AskOption> {
    item.get("options")
        .and_then(Value::as_array)
        .map(|options| {
            options
                .iter()
                .filter_map(|option| {
                    let option = record(Some(option));
                    let label = text(option.get("label"))?;
                    Some(AskOption {
                        label: Some(label),
                        description: text(option.get("description")),
                        recommended: option.get("recommended") == Some(&Value::Bool(true)),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Questions of an ask_user call from its arguments: the current shape,
/// missing ids (`q1`, `q2`, …) and the legacy flat
/// `{question, context?, recommendation?}` (id `answer`).
pub fn questions_from_args(args: &Value) -> Vec<AskQuestion> {
    let request = record(Some(args));
    let list: Vec<Map<String, Value>> = match request.get("questions") {
        Some(Value::Array(items)) => items.iter().map(|i| record(Some(i))).collect(),
        _ if text(request.get("question")).is_some() => {
            let mut legacy = request.clone();
            legacy.insert("id".into(), Value::String("answer".into()));
            vec![legacy]
        }
        _ => Vec::new(),
    };
    list.iter()
        .enumerate()
        .map(|(index, item)| AskQuestion {
            id: text(item.get("id")).unwrap_or_else(|| format!("q{}", index + 1)),
            question: text(item.get("question")),
            context: text(item.get("context")),
            recommendation: text(item.get("recommendation")),
            options: options_of(item),
            answer: None,
            skipped: false,
        })
        .collect()
}

/// The pending request's questions (`interaction.request.questions`).
pub fn questions_from_interaction(interaction: &ToolCallInteraction) -> Option<Vec<AskQuestion>> {
    match interaction {
        ToolCallInteraction::UserInput {
            request,
            resolution: None,
            ..
        } => serde_json::to_value(request)
            .ok()
            .map(|value| questions_from_args(&value)),
        _ => None,
    }
}

struct ResultQuestion {
    id: String,
    question: Option<String>,
    answer: Option<Answer>,
    skipped: bool,
}

/// An ask_user result: the current `{questions, dismissed}` or the legacy
/// flat `{question, response?, dismissed?}`.
fn parse_ask_result(raw: &Value) -> Option<(Vec<ResultQuestion>, bool)> {
    let result = as_record(raw);
    if let Some(Value::Array(items)) = result.get("questions") {
        let questions = items
            .iter()
            .filter_map(|item| {
                let item = record(Some(item));
                Some(ResultQuestion {
                    id: item.get("id")?.as_str()?.to_string(),
                    question: text(item.get("question")),
                    answer: item.get("answer").and_then(Answer::from_value),
                    skipped: item.get("skipped") == Some(&Value::Bool(true)),
                })
            })
            .collect();
        let dismissed = result.get("dismissed") == Some(&Value::Bool(true));
        return Some((questions, dismissed));
    }
    let question = text(result.get("question"));
    let response = text(result.get("response"));
    let dismissed = result.get("dismissed") == Some(&Value::Bool(true));
    if question.is_none() && response.is_none() && !dismissed {
        return None;
    }
    Some((
        vec![ResultQuestion {
            id: "answer".into(),
            question,
            answer: response.map(|text| Answer {
                option: None,
                text: Some(text),
            }),
            skipped: false,
        }],
        dismissed,
    ))
}

/// The argument questions with the recorded result merged in by id.
pub fn ask_user_view(args: &Value, raw_result: &Value) -> AskUserView {
    let mut questions = questions_from_args(args);
    let Some((recorded, dismissed)) = parse_ask_result(raw_result) else {
        return AskUserView {
            questions,
            dismissed: false,
        };
    };
    for question in &mut questions {
        if let Some(found) = recorded.iter().find(|r| r.id == question.id) {
            question.answer = found.answer.clone();
            question.skipped = found.skipped;
        }
    }
    for found in recorded {
        if questions.iter().any(|q| q.id == found.id) {
            continue;
        }
        questions.push(AskQuestion {
            id: found.id,
            question: found.question,
            answer: found.answer,
            skipped: found.skipped,
            ..AskQuestion::default()
        });
    }
    AskUserView {
        questions,
        dismissed,
    }
}

/// Streamed arguments as questions; open objects leave fields `None`.
pub fn draft_questions(source: &ArgSource) -> Vec<AskQuestion> {
    let entries = source.object_array_sources("questions", 5);
    if entries.is_empty() {
        return match source.string("question") {
            None => Vec::new(),
            Some(question) => vec![AskQuestion {
                id: "answer".into(),
                question: Some(question).filter(|q| !q.is_empty()),
                context: source.string("context"),
                recommendation: source.string("recommendation"),
                ..AskQuestion::default()
            }],
        };
    }
    entries
        .iter()
        .enumerate()
        .map(|(index, entry)| AskQuestion {
            id: entry
                .string("id")
                .unwrap_or_else(|| format!("q{}", index + 1)),
            question: entry.string("question").filter(|q| !q.is_empty()),
            context: entry.string("context"),
            recommendation: entry.string("recommendation"),
            options: entry
                .object_array_sources("options", 6)
                .iter()
                .map(|option| AskOption {
                    label: option.string("label").filter(|l| !l.is_empty()),
                    description: option.string("description").filter(|d| !d.is_empty()),
                    recommended: option.boolean("recommended") == Some(true),
                })
                .collect(),
            ..AskQuestion::default()
        })
        .collect()
}

/// What the user picked and typed for one question.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnswerDraft {
    pub option: Option<String>,
    pub text: String,
}

/// Answers to submit, in question order: trimmed, and questions with
/// nothing entered left out.
pub fn project_answers(
    question_ids: &[&str],
    drafts: &HashMap<String, AnswerDraft>,
) -> Vec<(String, Answer)> {
    question_ids
        .iter()
        .filter_map(|id| {
            let draft = drafts.get(*id)?;
            let option = draft.option.clone().filter(|o| !o.is_empty());
            let text = Some(draft.text.trim().to_string()).filter(|t| !t.is_empty());
            (option.is_some() || text.is_some())
                .then(|| ((*id).to_string(), Answer { option, text }))
        })
        .collect()
}

/// One question's unsent answer as kept between sessions.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredQuestion {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub option: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// The answer field was opened with "Add detail".
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub detail: bool,
}

impl StoredQuestion {
    fn is_empty(&self) -> bool {
        self.option.is_none() && self.text.trim().is_empty() && !self.detail
    }
}

/// One waiting call's unsent answers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredCall {
    pub questions: HashMap<String, StoredQuestion>,
    /// Milliseconds since the epoch.
    pub updated_at: i64,
}

/// Unsent answers per tool call id (the web's `askUserDrafts`).
pub type StoredDrafts = HashMap<String, StoredCall>;

/// The most calls kept; the least recently edited go first.
pub const MAX_STORED_CALLS: usize = 30;

/// Stores a call's answers; a call with nothing entered is removed.
pub fn put_stored_call(
    drafts: &mut StoredDrafts,
    tool_call_id: &str,
    mut questions: HashMap<String, StoredQuestion>,
    now: i64,
) {
    questions.retain(|_, q| !q.is_empty());
    if questions.is_empty() {
        drafts.remove(tool_call_id);
        return;
    }
    drafts.insert(
        tool_call_id.to_string(),
        StoredCall {
            questions,
            updated_at: now,
        },
    );
    while drafts.len() > MAX_STORED_CALLS {
        let oldest = drafts
            .iter()
            .min_by_key(|(_, c)| c.updated_at)
            .map(|(id, _)| id.clone());
        match oldest {
            Some(id) => drafts.remove(&id),
            None => break,
        };
    }
}

/// How long the "Confirm send" state waits for a second press
/// (`ASK_USER_CONFIRM_TIMEOUT_MS`).
pub const CONFIRM_TIMEOUT_MS: u64 = 4000;

/// What pressing Send does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendDecision {
    Send,
    /// Some questions are unanswered: the button now waits for a second press.
    Confirm,
    /// Nothing is answered.
    None,
}

/// Send rule of an ask_user card (`AskUserSendGate`): a fully answered card
/// sends at once; with unanswered questions the first press arms a confirm
/// state and the second sends. `now` is milliseconds on any monotonic clock
/// the caller keeps; the state also ends on [`reset`](Self::reset).
#[derive(Clone, Copy, Debug, Default)]
pub struct SendGate {
    armed_at: Option<u64>,
}

impl SendGate {
    pub fn confirming(&self, now: u64) -> bool {
        self.armed_at
            .is_some_and(|at| now.saturating_sub(at) < CONFIRM_TIMEOUT_MS)
    }

    pub fn press(&mut self, answered: usize, total: usize, now: u64) -> SendDecision {
        let confirmed = self.confirming(now);
        self.armed_at = None;
        if answered == 0 {
            SendDecision::None
        } else if answered >= total || confirmed {
            SendDecision::Send
        } else {
            self.armed_at = Some(now);
            SendDecision::Confirm
        }
    }

    /// An answer changed or focus left the Send button.
    pub fn reset(&mut self) {
        self.armed_at = None;
    }
}

/// What Enter in a question's answer field does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnterAction {
    /// Move to the answer field of this question.
    FocusQuestion(usize),
    /// The last question: Send, through the gate.
    Send,
}

pub fn enter_action(index: usize, total: usize) -> EnterAction {
    if index + 1 < total {
        EnterAction::FocusQuestion(index + 1)
    } else {
        EnterAction::Send
    }
}

/// Whether Send is disabled. A recording or transcription counts as
/// something to send: Send stops it and sends the transcript.
pub fn send_disabled(submitting: bool, answered: usize, voice_active: bool) -> bool {
    submitting || (answered == 0 && !voice_active)
}

/// The Send button's label.
pub fn send_label(
    total: usize,
    answered: usize,
    confirming: bool,
    sending: bool,
    transcribing: bool,
) -> String {
    if sending {
        (if transcribing {
            "Transcribing…"
        } else {
            "Sending…"
        })
        .to_string()
    } else if confirming {
        format!("Confirm send {answered}/{total}")
    } else if total > 1 {
        format!("Send {answered}/{total}")
    } else {
        "Send".to_string()
    }
}

/// A question section's state given the call's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AskPhase {
    /// Not yet askable (streaming, about to be asked) or not yet recorded.
    Idle,
    Waiting,
    Answered,
    Skipped,
    Dismissed,
}

pub fn question_phase(
    pending: bool,
    settled: bool,
    dismissed: bool,
    answer: Option<&Answer>,
) -> AskPhase {
    if pending {
        AskPhase::Waiting
    } else if !settled {
        AskPhase::Idle
    } else if answer.is_some_and(Answer::is_given) {
        AskPhase::Answered
    } else if dismissed {
        AskPhase::Dismissed
    } else {
        AskPhase::Skipped
    }
}

// --- plan_present -----------------------------------------------------------

/// A plan review's outcome (`PlanReviewRecord.status` or the result's
/// `outcome`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanStatus {
    Pending,
    Accepted,
    ChangesRequested,
    Discarded,
    /// Settled without a known review outcome.
    Unknown,
}

impl PlanStatus {
    fn parse(status: Option<&str>) -> Self {
        match status {
            Some("accepted" | "accepted_in_new_chat") => Self::Accepted,
            Some("changes_requested") => Self::ChangesRequested,
            Some("discarded") => Self::Discarded,
            _ => Self::Unknown,
        }
    }

    /// The footer chip (`statusMeta`).
    pub fn chip(self) -> Option<Chip> {
        match self {
            Self::Accepted => Some(Chip::new("Accepted").tone(Tone::Success)),
            Self::ChangesRequested => Some(Chip::new("Changes requested")),
            Self::Discarded => Some(Chip::new("Discarded")),
            Self::Pending => Some(Chip::new("Awaiting review").tone(Tone::Warning)),
            Self::Unknown => None,
        }
    }
}

/// What the confirmation of a pending review must echo back.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanConfirmation {
    pub target_profile: Value,
    pub expected_revision: Value,
    pub expected_digest: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlanReview {
    pub status: PlanStatus,
    pub title: Option<String>,
    pub path: Option<String>,
    /// The plan Markdown: the review's content, else its summary.
    pub content: String,
    /// Set while the review waits for the user.
    pub confirmation: Option<PlanConfirmation>,
    /// The target profile's name, for the profile preview.
    pub target_profile_name: Option<String>,
}

/// The plan card's data, or `None` when the call carries no review (a
/// failed call; the web then shows its result summary as muted text).
pub fn plan_review(row: &ToolRow) -> Option<PlanReview> {
    let pending = row.status == ToolStatus::AwaitingInput;
    if pending
        && let Some(ToolCallInteraction::PlanReview {
            request,
            resolution: None,
            ..
        }) = &row.interaction
    {
        let request = serde_json::to_value(request).unwrap_or(Value::Null);
        let request = record(Some(&request));
        let target = request.get("targetProfile").cloned().unwrap_or(Value::Null);
        return Some(PlanReview {
            status: PlanStatus::Pending,
            title: text(request.get("title")),
            path: text(request.get("path")),
            content: text(request.get("content"))
                .or_else(|| text(request.get("summary")))
                .unwrap_or_default(),
            target_profile_name: text(target.get("name")),
            confirmation: Some(PlanConfirmation {
                target_profile: target,
                expected_revision: request
                    .get("expectedRevision")
                    .cloned()
                    .unwrap_or(Value::Null),
                expected_digest: request
                    .get("expectedDigest")
                    .cloned()
                    .unwrap_or(Value::Null),
            }),
        });
    }
    let result = as_record(&row.result_preview);
    let details = record(result.get("details"));
    let review = record(result.get("review").or_else(|| details.get("review")));
    if text(review.get("id")).is_none() && text(review.get("content")).is_none() {
        return None;
    }
    let status = text(review.get("status")).or_else(|| text(result.get("outcome")));
    Some(PlanReview {
        status: PlanStatus::parse(status.as_deref()),
        title: text(review.get("title")),
        path: text(review.get("planPath")).or_else(|| arg_source(row).string("file_path")),
        content: text(review.get("content"))
            .or_else(|| text(review.get("summary")))
            .unwrap_or_default(),
        confirmation: None,
        target_profile_name: None,
    })
}

/// A settled plan call without a review: the result's feedback or text.
pub fn plan_summary(row: &ToolRow) -> Option<String> {
    let result = as_record(&row.result_preview);
    text(result.get("feedback"))
        .or_else(|| text(result.get("content")))
        .or_else(|| super::result::first_text_block(&row.result_preview))
}

/// The collapsed preview: the first `lines` lines (`planReviewPreview`).
pub fn plan_preview(content: &str, lines: usize) -> String {
    let all: Vec<&str> = content.split('\n').collect();
    if all.len() > lines {
        all[..lines].join("\n")
    } else {
        content.to_string()
    }
}

/// The resolution JSON for accepting a pending review. `model` is
/// `{provider, modelId}` and `reasoning` a level, when the user chose them.
pub fn plan_accept_resolution(
    confirmation: &PlanConfirmation,
    transition_id: &str,
    model: Option<Value>,
    reasoning: Option<String>,
) -> Value {
    let mut choices = Map::new();
    if let Some(model) = model {
        choices.insert("model".into(), model);
    }
    if let Some(reasoning) = reasoning {
        choices.insert("reasoningLevel".into(), Value::String(reasoning));
    }
    serde_json::json!({
        "kind": "plan_review",
        "decision": "approve",
        "confirmation": {
            "targetProfile": confirmation.target_profile,
            "expectedRevision": confirmation.expected_revision,
            "expectedDigest": confirmation.expected_digest,
            "transitionId": transition_id,
            "choices": choices,
        },
    })
}

// --- sub-agents -------------------------------------------------------------

/// A sub-agent's live state, as the lead's snapshot reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveState {
    Idle,
    Running,
    Waiting,
    Failed,
    Interrupted,
}

impl LiveState {
    pub fn parse(state: &str) -> Self {
        match state {
            "running" => Self::Running,
            "waiting" => Self::Waiting,
            "failed" => Self::Failed,
            "interrupted" | "stopped" => Self::Interrupted,
            _ => Self::Idle,
        }
    }

    /// Label and tone on assignment rows (`subagentLiveState`).
    pub fn status(self) -> EntityStatus {
        let (label, tone) = match self {
            Self::Running => ("working", Tone::Info),
            Self::Waiting => ("needs you", Tone::Warning),
            Self::Failed => ("failed", Tone::Destructive),
            Self::Interrupted => ("stopped", Tone::Warning),
            Self::Idle => ("idle", Tone::Neutral),
        };
        EntityStatus {
            label: label.into(),
            tone,
        }
    }
}

/// A live sub-agent of the lead conversation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubagentRef {
    pub id: String,
    pub name: String,
    pub state: LiveState,
}

/// The child conversation an assignment name refers to, case-insensitively.
pub fn find_subagent<'a>(agents: &'a [SubagentRef], name: &str) -> Option<&'a SubagentRef> {
    let key = name.trim().to_lowercase();
    agents.iter().find(|a| a.name.trim().to_lowercase() == key)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntityStatus {
    pub label: String,
    pub tone: Tone,
}

/// One entity row (`EntityItem`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntityItem {
    pub key: String,
    /// `None` while the argument streams in (a skeleton).
    pub title: Option<String>,
    pub detail: Option<String>,
    pub body: Option<String>,
    /// A result line shown in place of the body (a rejection reason).
    pub outcome: Option<String>,
    pub status: Option<EntityStatus>,
    pub follow_up: bool,
    /// Looked up among live sub-agents for the live dot and Open pill.
    pub agent_name: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PromptLine {
    pub name: String,
    pub profile: Option<String>,
    /// `created`, `follow_up` or `rejected`.
    pub disposition: String,
    pub reason: Option<String>,
    pub queued_state: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Assignment {
    pub name: String,
    pub profile: Option<String>,
    pub prompt: String,
    pub disposition: Option<String>,
    pub reason: Option<String>,
    pub queued_state: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StatusRow {
    pub name: String,
    pub profile: Option<String>,
    pub state: String,
    pub context: Option<String>,
    pub context_percent: Option<f64>,
    pub last_activity_at: Option<String>,
    pub activity: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StopLine {
    pub name: String,
    /// `stopped`, `already_idle`, `not_found` or `failed`.
    pub outcome: String,
    pub run_ms: Option<f64>,
    pub reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SubagentView {
    Prompt {
        context: Option<String>,
        assignments: Vec<Assignment>,
    },
    Status {
        name: Option<String>,
        rows: Vec<StatusRow>,
        header: Option<String>,
        body: Option<String>,
    },
    Stop {
        names: Vec<String>,
        lines: Vec<StopLine>,
    },
}

fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n').map(str::trim).filter(|l| !l.is_empty())
}

fn structured_prompt_lines(details: Option<&Value>) -> Option<Vec<PromptLine>> {
    let items = details?.get("assignments")?.as_array()?;
    Some(
        items
            .iter()
            .filter_map(|item| {
                Some(PromptLine {
                    name: item.get("name")?.as_str()?.to_string(),
                    profile: text(item.get("profile")),
                    disposition: item.get("disposition")?.as_str()?.to_string(),
                    reason: text(item.get("reason")),
                    queued_state: text(item.get("queuedState")),
                })
            })
            .collect(),
    )
}

/// `name (profile): created` or `name (profile): follow-up queued (running)`.
pub fn parse_prompt_result(result: Option<&str>, details: Option<&Value>) -> Vec<PromptLine> {
    if let Some(lines) = structured_prompt_lines(details) {
        return lines;
    }
    lines(result.unwrap_or_default())
        .filter_map(|line| {
            // `^(.+?) \(([^()]+)\): (.+)$`
            let (head, outcome) = line.split_once("): ")?;
            let open = head.rfind(" (")?;
            let (name, profile) = (&head[..open], &head[open + 2..]);
            if name.is_empty() || profile.is_empty() || profile.contains(['(', ')']) {
                return None;
            }
            let base = PromptLine {
                name: name.to_string(),
                profile: Some(profile.to_string()),
                ..PromptLine::default()
            };
            if outcome == "created" {
                Some(PromptLine {
                    disposition: "created".into(),
                    ..base
                })
            } else if outcome.starts_with("follow-up") {
                let queued = outcome
                    .trim_end()
                    .strip_suffix(')')
                    .and_then(|s| s.rsplit_once('('))
                    .map(|(_, state)| state.to_string())
                    .filter(|s| !s.contains(['(', ')']));
                Some(PromptLine {
                    disposition: "follow_up".into(),
                    queued_state: queued,
                    ..base
                })
            } else {
                None
            }
        })
        .collect()
}

/// One assignment per argument entry, in argument order, joined with the
/// result lines by name; a nameless entry takes the result line at its
/// position, and result lines beyond the entries are appended.
pub fn subagent_assignments(
    args: &Map<String, Value>,
    result: Option<&str>,
    details: Option<&Value>,
) -> Vec<Assignment> {
    let lines = parse_prompt_result(result, details);
    let by_name: HashMap<String, &PromptLine> =
        lines.iter().map(|l| (l.name.to_lowercase(), l)).collect();
    let raw: Vec<Map<String, Value>> = args
        .get("assignments")
        .and_then(Value::as_array)
        .map(|items| items.iter().map(|i| record(Some(i))).collect())
        .unwrap_or_default();
    let named: Vec<String> = raw
        .iter()
        .filter_map(|r| text(r.get("name")).map(|n| n.to_lowercase()))
        .collect();
    (0..raw.len().max(lines.len()))
        .map(|index| {
            let entry = raw.get(index).cloned().unwrap_or_default();
            let name = text(entry.get("name"));
            let line = match &name {
                Some(name) => by_name.get(&name.to_lowercase()).copied(),
                None => lines
                    .get(index)
                    .filter(|l| !named.contains(&l.name.to_lowercase())),
            };
            Assignment {
                name: name
                    .or_else(|| line.map(|l| l.name.clone()))
                    .unwrap_or_default(),
                profile: text(entry.get("profile"))
                    .or_else(|| line.and_then(|l| l.profile.clone())),
                prompt: entry
                    .get("prompt")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                disposition: line.map(|l| l.disposition.clone()),
                reason: line.and_then(|l| l.reason.clone()),
                queued_state: line.and_then(|l| l.queued_state.clone()),
            }
        })
        .collect()
}

fn structured_status_rows(details: Option<&Value>) -> Option<Vec<StatusRow>> {
    let agents = details?.get("agents")?.as_array()?;
    Some(
        agents
            .iter()
            .filter_map(|agent| {
                let percent = agent.get("contextPercent").and_then(Value::as_f64);
                Some(StatusRow {
                    name: agent.get("name")?.as_str()?.to_string(),
                    profile: text(agent.get("profile")),
                    state: agent.get("state")?.as_str()?.to_string(),
                    context: percent.map(|p| format!("{}%", super::args::js_number(p))),
                    context_percent: percent,
                    last_activity_at: text(agent.get("lastActivityAt")),
                    activity: None,
                })
            })
            .collect(),
    )
}

/// `name · profile · state · ctx 34% · active 20s ago`; the state may carry
/// a reason (`waiting: 1 background command`).
pub fn parse_status_listing(result: Option<&str>, details: Option<&Value>) -> Vec<StatusRow> {
    if let Some(rows) = structured_status_rows(details) {
        return rows;
    }
    lines(result.unwrap_or_default())
        .filter_map(|line| {
            let fields: Vec<&str> = line.split(" · ").map(str::trim).collect();
            if fields.len() < 3 {
                return None;
            }
            let rest = &fields[3..];
            let context = rest
                .iter()
                .find(|f| {
                    f.starts_with("ctx")
                        && (f.len() == 3 || !f.as_bytes()[3].is_ascii_alphanumeric())
                })
                .copied();
            let activity = rest
                .iter()
                .filter(|f| Some(**f) != context)
                .copied()
                .collect::<Vec<_>>()
                .join(" · ");
            Some(StatusRow {
                name: fields[0].to_string(),
                profile: Some(fields[1].to_string()),
                state: fields[2].to_string(),
                context: context.map(|c| c.trim_start_matches("ctx").trim_start().to_string()),
                activity: Some(activity).filter(|a| !a.is_empty()),
                ..StatusRow::default()
            })
        })
        .collect()
}

/// A single sub-agent's answer: a header line, then the response or
/// recent activity.
pub fn parse_status_detail(result: Option<&str>) -> (Option<String>, Option<String>) {
    let trimmed = result.unwrap_or_default().trim();
    if trimmed.is_empty() {
        return (None, None);
    }
    match trimmed.split_once('\n') {
        None => (Some(trimmed.to_string()), None),
        Some((head, body)) => (
            Some(head.trim().to_string()),
            Some(body.trim().to_string()).filter(|b| !b.is_empty()),
        ),
    }
}

/// `name: stopped` style lines, one per sub-agent.
pub fn parse_stop_result(result: Option<&str>, details: Option<&Value>) -> Vec<StopLine> {
    if let Some(results) = details
        .and_then(|d| d.get("results"))
        .and_then(Value::as_array)
    {
        return results
            .iter()
            .filter_map(|r| {
                Some(StopLine {
                    name: r.get("name")?.as_str()?.to_string(),
                    outcome: r.get("outcome")?.as_str()?.to_string(),
                    run_ms: r.get("runMs").and_then(Value::as_f64),
                    reason: text(r.get("reason")),
                })
            })
            .collect();
    }
    lines(result.unwrap_or_default())
        .filter_map(|line| {
            let (name, raw) = line.split_once(": ")?;
            if name.is_empty() || raw.is_empty() {
                return None;
            }
            let word = |s: &str, w: &str| {
                s.starts_with(w)
                    && s[w.len()..]
                        .chars()
                        .next()
                        .is_none_or(|c| !c.is_alphanumeric() && c != '_')
            };
            let outcome = if word(raw, "stopped") {
                "stopped"
            } else if word(raw, "already_idle")
                || word(raw, "already idle")
                || raw == "was not running"
                || raw.starts_with("nothing to stop")
            {
                "already_idle"
            } else if raw.contains("not_found") || raw.contains("not found") {
                "not_found"
            } else {
                "failed"
            };
            Some(StopLine {
                name: name.to_string(),
                outcome: outcome.into(),
                run_ms: None,
                reason: (outcome == "failed").then(|| raw.to_string()),
            })
        })
        .collect()
}

/// The typed view of a settled or running sub-agent call.
pub fn subagent_view(row: &ToolRow) -> Option<SubagentView> {
    let source = arg_source(row);
    let parsed = parse_tool_result(&row.result_preview);
    let details = parsed.as_ref().and_then(|r| r.details.clone());
    let output = result_output_text(parsed.as_ref(), &row.result_preview, None);
    let output = Some(output.as_str()).filter(|o| !o.is_empty());
    match row.name.as_str() {
        "subagent_prompt" => {
            let mut args = Map::new();
            if let Some(Value::Array(items)) = source.value("assignments") {
                args.insert("assignments".into(), Value::Array(items));
            }
            Some(SubagentView::Prompt {
                context: source
                    .string("context")
                    .map(|c| c.trim().to_string())
                    .filter(|c| !c.is_empty()),
                assignments: subagent_assignments(&args, output, details.as_ref()),
            })
        }
        "subagent_status" => {
            let name = source.string("name");
            let (header, body) = if name.is_some() {
                parse_status_detail(output)
            } else {
                (None, None)
            };
            Some(SubagentView::Status {
                rows: parse_status_listing(output, details.as_ref()),
                name,
                header,
                body,
            })
        }
        "subagent_stop" => Some(SubagentView::Stop {
            names: source.strings("names").unwrap_or_default(),
            lines: parse_stop_result(output, details.as_ref()),
        }),
        _ => None,
    }
}

/// Tone of a text state (`running …`, `waiting: …`, `failed …`).
pub fn text_state_tone(state: &str) -> Tone {
    if state.starts_with("running") {
        Tone::Info
    } else if state.starts_with("waiting") {
        Tone::Warning
    } else if state.starts_with("failed") {
        Tone::Destructive
    } else {
        Tone::Neutral
    }
}

/// `active 20s ago` from an RFC 3339 time; past a minute it reads like
/// every other age (`active 5m ago`).
pub fn active_ago(iso: &str, now_ms: i64) -> Option<String> {
    let then = chrono::DateTime::parse_from_rfc3339(iso)
        .ok()?
        .timestamp_millis();
    let seconds = ((now_ms - then) / 1000).max(0);
    if seconds < 60 {
        return Some(format!("active {seconds}s ago"));
    }
    let (min, hr, day) = (seconds / 60, seconds / 3600, seconds / 86_400);
    let age = match () {
        _ if min < 60 => format!("{min}m"),
        _ if hr < 24 => format!("{hr}h"),
        _ if day < 7 => format!("{day}d"),
        _ if day / 7 < 5 => format!("{}w", day / 7),
        _ if day / 30 < 12 => format!("{}mo", day / 30),
        _ => format!("{}y", day / 30 / 12),
    };
    Some(format!("active {age} ago"))
}

fn status(label: &str, tone: Tone) -> Option<EntityStatus> {
    Some(EntityStatus {
        label: label.into(),
        tone,
    })
}

/// Rows of a prompt call: one per assignment, with the result's disposition.
pub fn prompt_entities(assignments: &[Assignment], details: Option<&Value>) -> Vec<EntityItem> {
    let results: HashMap<String, PromptLine> = structured_prompt_lines(details)
        .unwrap_or_default()
        .into_iter()
        .map(|l| (l.name.to_lowercase(), l))
        .collect();
    assignments
        .iter()
        .enumerate()
        .map(|(index, assignment)| {
            let result = (!assignment.name.is_empty())
                .then(|| results.get(&assignment.name.to_lowercase()))
                .flatten();
            let disposition = result
                .map(|r| r.disposition.clone())
                .or_else(|| assignment.disposition.clone());
            let rejected = disposition.as_deref() == Some("rejected");
            let queued = assignment.queued_state.clone();
            let name = Some(assignment.name.clone()).filter(|n| !n.is_empty());
            EntityItem {
                key: index.to_string(),
                title: name.clone(),
                detail: result
                    .and_then(|r| r.profile.clone())
                    .or_else(|| assignment.profile.clone()),
                body: Some(assignment.prompt.clone()).filter(|p| !p.is_empty()),
                outcome: rejected
                    .then(|| {
                        result
                            .and_then(|r| r.reason.clone())
                            .or_else(|| assignment.reason.clone())
                    })
                    .flatten(),
                status: match disposition.as_deref() {
                    Some("rejected") => status("rejected", Tone::Destructive),
                    Some("follow_up") => status(
                        queued.as_deref().unwrap_or("queued"),
                        text_state_tone(queued.as_deref().unwrap_or_default()),
                    ),
                    Some("created") => status("created", Tone::Neutral),
                    _ => None,
                },
                follow_up: disposition.as_deref() == Some("follow_up"),
                agent_name: if rejected { None } else { name },
            }
        })
        .collect()
}

/// Rows of a status call: context and activity per sub-agent.
pub fn status_entities(rows: &[StatusRow], structured: bool, now_ms: i64) -> Vec<EntityItem> {
    rows.iter()
        .enumerate()
        .map(|(index, row)| {
            let (context, activity) = if structured {
                (
                    row.context_percent
                        .map(|p| format!("ctx {}%", p.round() as i64)),
                    row.last_activity_at
                        .as_deref()
                        .and_then(|at| active_ago(at, now_ms)),
                )
            } else {
                (
                    row.context.as_ref().map(|c| format!("ctx {c}")),
                    row.activity.clone(),
                )
            };
            let body = [context, activity]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ");
            EntityItem {
                key: index.to_string(),
                title: Some(row.name.clone()),
                detail: row.profile.clone(),
                body: Some(body).filter(|b| !b.is_empty()),
                status: Some(if structured {
                    LiveState::parse(&row.state).status()
                } else {
                    EntityStatus {
                        label: row.state.clone(),
                        tone: text_state_tone(&row.state),
                    }
                }),
                agent_name: Some(row.name.clone()),
                ..EntityItem::default()
            }
        })
        .collect()
}

fn stop_status(outcome: &str) -> EntityStatus {
    let (label, tone) = match outcome {
        "stopped" => ("stopped", Tone::Neutral),
        "already_idle" => ("already idle", Tone::Neutral),
        "not_found" => ("not found", Tone::Warning),
        _ => ("failed", Tone::Destructive),
    };
    EntityStatus {
        label: label.into(),
        tone,
    }
}

/// Rows of a stop call: the outcome and run time per sub-agent.
pub fn stop_entities(names: &[String], lines: &[StopLine]) -> Vec<EntityItem> {
    if lines.is_empty() {
        return names
            .iter()
            .enumerate()
            .map(|(index, name)| EntityItem {
                key: index.to_string(),
                title: Some(name.clone()),
                agent_name: Some(name.clone()),
                ..EntityItem::default()
            })
            .collect();
    }
    lines
        .iter()
        .enumerate()
        .map(|(index, line)| {
            let status = stop_status(&line.outcome);
            let body = [
                Some(status.label.clone()),
                line.run_ms.map(|ms| format!("ran {}", format_duration(ms))),
                line.reason.clone(),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
            EntityItem {
                key: index.to_string(),
                title: Some(line.name.clone()),
                body: Some(body).filter(|b| !b.is_empty()),
                status: Some(status),
                ..EntityItem::default()
            }
        })
        .collect()
}

/// The persistent argument rows while the call drafts or runs: one per
/// assignment or name, a neutral "Pending" dot once the entry is complete.
pub fn argument_entities(row: &ToolRow) -> (Vec<EntityItem>, Option<String>) {
    let source = arg_source(row);
    match row.name.as_str() {
        "subagent_prompt" => {
            let items = source
                .object_array_sources("assignments", usize::MAX)
                .iter()
                .enumerate()
                .map(|(index, item)| EntityItem {
                    key: index.to_string(),
                    title: item.string("name"),
                    detail: item.string("profile"),
                    body: item.string("prompt"),
                    agent_name: item.string("name"),
                    status: item.complete().then(|| EntityStatus {
                        label: "Pending".into(),
                        tone: Tone::Neutral,
                    }),
                    ..EntityItem::default()
                })
                .collect();
            (items, source.string("context"))
        }
        "subagent_stop" => (
            source
                .strings("names")
                .unwrap_or_default()
                .into_iter()
                .enumerate()
                .map(|(index, name)| EntityItem {
                    key: index.to_string(),
                    title: Some(name.clone()),
                    agent_name: Some(name),
                    ..EntityItem::default()
                })
                .collect(),
            None,
        ),
        _ => (Vec::new(), None),
    }
}

/// The argument rows filled with a settled result, keeping each row's key
/// (`enrichEntities`): exact argument text wins, the result fills gaps.
pub fn enrich_entities(row: &ToolRow, items: Vec<EntityItem>) -> Vec<EntityItem> {
    let Some(view) = subagent_view(row) else {
        return items;
    };
    let details = parse_tool_result(&row.result_preview).and_then(|r| r.details);
    let enriched = match &view {
        SubagentView::Prompt { assignments, .. } => prompt_entities(assignments, details.as_ref()),
        SubagentView::Stop { names, lines } => stop_entities(names, lines),
        SubagentView::Status { .. } => Vec::new(),
    };
    let fill = |a: Option<String>, b: Option<String>| a.filter(|s| !s.is_empty()).or(b);
    let count = items.len();
    let mut rows: Vec<EntityItem> = items
        .into_iter()
        .enumerate()
        .map(|(index, item)| match enriched.get(index).cloned() {
            None => item,
            Some(next) => EntityItem {
                key: item.key,
                title: fill(item.title, next.title),
                detail: fill(item.detail, next.detail),
                body: fill(item.body, next.body),
                status: next.status.or(item.status),
                outcome: next.outcome,
                follow_up: next.follow_up,
                agent_name: next.agent_name,
            },
        })
        .collect();
    rows.extend(enriched.into_iter().skip(count));
    rows
}

/// Header argument and footer chips of the sub-agent cards
/// (`subagentPresentation`).
pub fn subagent_chips(view: &SubagentView) -> (Option<String>, Vec<Chip>) {
    match view {
        SubagentView::Prompt { assignments, .. } => {
            let count = |d: &str| {
                assignments
                    .iter()
                    .filter(|a| a.disposition.as_deref() == Some(d))
                    .count()
            };
            let mut chips = Vec::new();
            if count("created") > 0 {
                chips.push(Chip::new(format!("{} created", count("created"))));
            }
            if count("follow_up") > 0 {
                chips.push(Chip::new(format!("{} follow-up", count("follow_up"))));
            }
            (
                (!assignments.is_empty()).then(|| plural_s(assignments.len(), "sub-agent")),
                chips,
            )
        }
        SubagentView::Status {
            name, rows, header, ..
        } => {
            let mut chips = Vec::new();
            match name {
                Some(_) => {
                    if !parse_status_listing(header.as_deref(), None).is_empty() {
                        chips.extend(
                            header
                                .as_deref()
                                .unwrap_or_default()
                                .split(" · ")
                                .skip(1)
                                .map(str::trim)
                                .filter(|t| !t.is_empty())
                                .map(Chip::new),
                        );
                    }
                }
                None if !rows.is_empty() => {
                    chips.push(Chip::new(plural_s(rows.len(), "sub-agent")))
                }
                None => {}
            }
            (
                Some(name.clone().unwrap_or_else(|| "all sub-agents".into())),
                chips,
            )
        }
        SubagentView::Stop { names, .. } => (
            (!names.is_empty()).then(|| plural_s(names.len(), "sub-agent")),
            Vec::new(),
        ),
    }
}

// --- approvals --------------------------------------------------------------

/// Where an approval may be remembered (`persistScope`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PersistScope {
    Conversation,
    Project,
    User,
}

impl PersistScope {
    pub const ALL: [PersistScope; 3] = [Self::Conversation, Self::Project, Self::User];

    pub fn wire(self) -> &'static str {
        match self {
            Self::Conversation => "conversation",
            Self::Project => "project",
            Self::User => "user",
        }
    }

    /// The menu item.
    pub fn label(self) -> &'static str {
        match self {
            Self::Conversation => "Allow in this conversation",
            Self::Project => "Always approve in project",
            Self::User => "Always approve for user",
        }
    }

    /// The menu item's tooltip, naming what is remembered.
    pub fn title(self, target: &str) -> String {
        match self {
            Self::Conversation => format!("Allow {target} in this conversation"),
            Self::Project => format!("Always approve {target} in this project"),
            Self::User => format!("Always approve {target} for this user"),
        }
    }
}

/// A pending approval of a call.
#[derive(Clone, Debug, PartialEq)]
pub struct ApprovalPrompt {
    pub reason: String,
    /// Suggested permission rules that parse as rules; durable grants need
    /// at least one.
    pub rules: Vec<Value>,
}

impl ApprovalPrompt {
    /// The approval the call waits for, if any (`resolveToolApproval`).
    pub fn of(row: &ToolRow) -> Option<Self> {
        if row.status != ToolStatus::AwaitingApproval {
            return None;
        }
        match &row.interaction {
            Some(ToolCallInteraction::Approval {
                request,
                resolution: None,
                ..
            }) => Some(Self {
                reason: request.reason.clone(),
                rules: request
                    .suggested_rules
                    .iter()
                    .filter_map(|rule| serde_json::to_value(rule).ok())
                    .filter(is_permission_rule)
                    .collect(),
            }),
            _ => None,
        }
    }

    /// The durable scopes offered: every scope once there is a rule to keep
    /// (the adapter offers all four scopes).
    pub fn persist_scopes(&self) -> &'static [PersistScope] {
        if self.rules.is_empty() {
            &[]
        } else {
            &PersistScope::ALL
        }
    }

    /// What a durable grant covers (`reviewedRuleLabel`).
    pub fn reviewed_target(&self) -> String {
        let tools = |rule: &Value| -> Option<Vec<String>> {
            rule.get("when")?.get("toolNames")?.as_array().map(|n| {
                n.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
        };
        if !self.rules.is_empty()
            && self.rules.iter().all(|r| {
                tools(r).and_then(|t| t.first().cloned()).as_deref() == Some("quick_script")
            })
        {
            return self
                .rules
                .iter()
                .map(|r| {
                    text(r.get("description"))
                        .or_else(|| text(r.get("id")))
                        .unwrap_or_default()
                })
                .collect::<Vec<_>>()
                .join("; ");
        }
        let Some(rule) = self.rules.first() else {
            return "this request".into();
        };
        let tool = tools(rule)
            .map(|t| t.join(", "))
            .unwrap_or_else(|| "matching tools".into());
        let primary = rule.get("when").and_then(|w| w.get("primaryArgument"));
        match primary {
            Some(p) if p.get("operator").and_then(Value::as_str) == Some("equals") => {
                let value = match p.get("value") {
                    Some(Value::String(s)) => s.clone(),
                    Some(other) => other.to_string(),
                    None => String::new(),
                };
                format!("{tool}: exact {value}")
            }
            _ => tool,
        }
    }
}

/// A suggested rule the approval can persist (a `permissionRuleSchema`
/// object: an id, an effect and a `when` matcher).
fn is_permission_rule(rule: &Value) -> bool {
    rule.get("id").and_then(Value::as_str).is_some()
        && rule.get("when").is_some_and(Value::is_object)
}

/// The resolution JSON of an approval decision.
pub fn approval_resolution(approve: bool, scope: Option<PersistScope>) -> Value {
    let mut value = serde_json::json!({
        "kind": "approval",
        "decision": if approve { "approve" } else { "deny" },
    });
    if approve && let Some(scope) = scope {
        value["persistScope"] = Value::String(scope.wire().into());
    }
    value
}

/// A pending configuration block (`resolveConfigurationBlocked`): each
/// diagnostic's code and location.
pub fn configuration_block(row: &ToolRow) -> Option<Vec<(String, String)>> {
    match &row.interaction {
        Some(ToolCallInteraction::ConfigurationBlocked {
            request,
            resolution: None,
            ..
        }) => {
            let request = serde_json::to_value(request).ok()?;
            Some(
                request
                    .get("diagnostics")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .map(|d| {
                                let field = |k: &str| {
                                    d.get(k)
                                        .and_then(Value::as_str)
                                        .unwrap_or_default()
                                        .to_string()
                                };
                                let path = Some(field("path"))
                                    .filter(|p| !p.is_empty())
                                    .unwrap_or_else(|| field("document"));
                                (field("code"), format!("{path}{}", field("pointer")))
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            )
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "tests/interactive.rs"]
mod tests;
