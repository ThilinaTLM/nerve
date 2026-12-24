//! What the notifications bell lists, derived from the daemon's activities
//! and the conversations that need the user (the web app's
//! `presentation/activity/notifications.ts` and `needs-you.ts`).

use std::collections::{HashMap, HashSet};

use chrono::DateTime;
use nerve_client::contracts::{
    Activity, ActivityStatus, ActivityUnreadableConversationsItem as Unreadable,
    ConversationSummary, ConversationSummaryPendingInputVariant0Kind as PendingKind,
};

use crate::activity::{Indicator, pending_input_title};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Attention,
    Running,
    Failed,
    Cancelled,
    Succeeded,
}

/// What an item is about; the popover shows it as the entry's icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Approval,
    Question,
    Plan,
    Configuration,
    Conversation,
    /// Stored conversations that could not be read.
    Conversations,
    Git,
    Download,
    Maintenance,
    Files,
    Background,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChildStatus {
    Done,
    Running,
    Queued,
    Failed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Child {
    pub id: String,
    pub title: String,
    pub status: ChildStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Open,
    Stop,
    Retry,
    Settings,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NotificationItem {
    /// The activity id, or `attention:<conversation>` / `failed:<conversation>`.
    pub id: String,
    pub kind: Kind,
    pub source: Source,
    pub title: String,
    /// Muted line: repository, or project · conversation.
    pub context: String,
    /// Error text, shown clamped under the context.
    pub detail: Option<String>,
    /// Start time while running, otherwise when it finished or began waiting
    /// (milliseconds since the epoch).
    pub at_ms: i64,
    pub progress: Option<(f64, f64)>,
    pub children: Vec<Child>,
    pub action: Option<Action>,
    pub unread: bool,
    pub conversation_id: Option<String>,
    /// Lists under "Needs attention" without being a request for input.
    pub needs_attention: bool,
    /// The settings page the item is about.
    pub settings_page: Option<String>,
    pub unreadable: Vec<Unreadable>,
}

impl NotificationItem {
    /// 0 needs attention, 1 running, 2 finished.
    pub fn rank(&self) -> u8 {
        if self.kind == Kind::Attention || self.needs_attention {
            0
        } else if self.kind == Kind::Running {
            1
        } else {
            2
        }
    }

    pub fn is_running(&self) -> bool {
        self.kind == Kind::Running
    }

    /// Finished work, and any notice the client raised itself: nothing else
    /// would remove that one.
    pub fn is_dismissible(&self) -> bool {
        self.rank() == 2 || self.id.starts_with(LOCAL_PREFIX)
    }

    /// Settled work with nothing to say or do folds to one line.
    pub fn is_compact(&self) -> bool {
        self.rank() == 2
            && self.detail.is_none()
            && self.unreadable.is_empty()
            && self.children.is_empty()
            && matches!(self.action, None | Some(Action::Open))
    }
}

/// How severe a local notice is. `Warning` and `Info` are for the surfaces
/// that migrate to `Hub::notify`.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Error,
    Warning,
    Info,
}

/// A notice raised by the client itself (see `Hub::notify`): transient,
/// never persisted.
#[derive(Clone, Debug, PartialEq)]
pub struct LocalNotice {
    pub level: Level,
    pub title: String,
    pub detail: String,
}

/// The position of a held local notice with the same title and detail: a
/// repeat (a poll or refresh failing again) updates it instead of stacking.
pub fn duplicate_of(held: &[(u64, LocalNotice, i64)], notice: &LocalNotice) -> Option<usize> {
    held.iter()
        .position(|(_, n, _)| n.title == notice.title && n.detail == notice.detail)
}

/// The id prefix of local items.
pub const LOCAL_PREFIX: &str = "local:";

impl LocalNotice {
    pub fn item(&self, serial: u64, at_ms: i64, unread: bool) -> NotificationItem {
        NotificationItem {
            id: format!("{LOCAL_PREFIX}{serial}"),
            kind: match self.level {
                Level::Error => Kind::Failed,
                Level::Warning => Kind::Attention,
                Level::Info => Kind::Succeeded,
            },
            source: Source::Other,
            title: self.title.clone(),
            context: String::new(),
            detail: (!self.detail.is_empty()).then(|| self.detail.clone()),
            at_ms,
            progress: None,
            children: Vec::new(),
            action: None,
            unread,
            conversation_id: None,
            needs_attention: false,
            settings_page: None,
            unreadable: Vec::new(),
        }
    }
}

pub struct Input<'a> {
    pub activities: &'a [Activity],
    /// Root conversations of every project.
    pub conversations: &'a [&'a ConversationSummary],
    pub project_names: &'a HashMap<String, String>,
    pub active_project_id: Option<&'a str>,
    /// Conversations whose finished result the user has not opened.
    pub unseen: &'a HashSet<String>,
    pub read_ids: &'a HashSet<String>,
}

pub fn is_running(activity: &Activity) -> bool {
    matches!(
        activity.status,
        ActivityStatus::Queued | ActivityStatus::Running
    )
}

fn is_failure(activity: &Activity) -> bool {
    matches!(
        activity.status,
        ActivityStatus::Failed | ActivityStatus::Interrupted
    )
}

fn millis(time: &str) -> i64 {
    DateTime::parse_from_rfc3339(time)
        .map(|t| t.timestamp_millis())
        .unwrap_or(0)
}

fn repository_name(path: Option<&str>) -> Option<String> {
    // "." is the project root; the project name already covers it.
    path.and_then(|p| p.split(['/', '\\']).rfind(|s| !s.is_empty()))
        .filter(|name| *name != ".")
        .map(str::to_string)
}

/// Whether `segment` appears in `title` as a whole word, ignoring case.
fn in_title(title: &str, segment: &str) -> bool {
    let title = title.to_lowercase();
    let segment = segment.to_lowercase();
    title.match_indices(&segment).any(|(start, found)| {
        let before = title[..start].chars().next_back();
        let after = title[start + found.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

fn source_of(kind: &str) -> Source {
    match kind.split('.').next().unwrap_or("") {
        "git" => Source::Git,
        "packs" => Source::Download,
        "maintenance" => Source::Maintenance,
        "files" => Source::Files,
        "background-job" => Source::Background,
        _ => Source::Other,
    }
}

fn child_status(activity: &Activity) -> ChildStatus {
    match activity.status {
        ActivityStatus::Succeeded => ChildStatus::Done,
        ActivityStatus::Queued => ChildStatus::Queued,
        ActivityStatus::Running => ChildStatus::Running,
        _ => ChildStatus::Failed,
    }
}

fn activity_item(activity: &Activity, children: &[&Activity], input: &Input) -> NotificationItem {
    let running = is_running(activity);
    let scope = activity.scope.as_ref();
    let project_name = scope
        .and_then(|s| s.project_id.as_deref().map(|id| (id, s)))
        .filter(|(id, _)| Some(*id) != input.active_project_id)
        .and_then(|(id, s)| s.project_name.clone().or_else(|| Some(id.to_string())));
    let finished_children = children
        .iter()
        .filter(|c| c.status == ActivityStatus::Succeeded)
        .count();
    let unreadable = activity
        .unreadable_conversations
        .clone()
        .unwrap_or_default();
    let context = if unreadable.is_empty() {
        [
            project_name,
            repository_name(scope.and_then(|s| s.repository_path.as_deref())),
            running
                .then(|| activity.phase.clone().or_else(|| activity.message.clone()))
                .flatten(),
            (running && !children.is_empty())
                .then(|| format!("{finished_children} of {}", children.len())),
        ]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty() && !in_title(&activity.title, s))
        .collect::<Vec<_>>()
        .join(" · ")
    } else {
        unreadable_context(&unreadable)
    };
    let progress = activity
        .progress
        .as_ref()
        .map(|p| (p.completed, p.total))
        .or_else(|| {
            (!children.is_empty()).then_some((finished_children as f64, children.len() as f64))
        });
    let action = if running && activity.actions.cancel {
        Some(Action::Stop)
    } else if activity.actions.retry {
        Some(Action::Retry)
    } else if activity.settings_page.is_some() {
        Some(Action::Settings)
    } else {
        None
    };
    NotificationItem {
        id: activity.id.clone(),
        source: if unreadable.is_empty() {
            source_of(&activity.kind)
        } else {
            Source::Conversations
        },
        needs_attention: activity.notice == Some(true)
            || !unreadable.is_empty()
            // A settings link means "fix it there" only when the work failed.
            || (activity.settings_page.is_some() && is_failure(activity)),
        kind: if running {
            Kind::Running
        } else if is_failure(activity) {
            Kind::Failed
        } else if activity.status == ActivityStatus::Cancelled {
            Kind::Cancelled
        } else {
            Kind::Succeeded
        },
        title: activity.title.clone(),
        context,
        detail: if unreadable.is_empty() {
            is_failure(activity)
                .then(|| {
                    activity
                        .error
                        .as_ref()
                        .map(|e| e.message.clone())
                        .or_else(|| activity.message.clone())
                })
                .flatten()
        } else {
            shared_error(&unreadable).map(str::to_string)
        },
        at_ms: millis(if running {
            &activity.started_at
        } else {
            activity
                .finished_at
                .as_deref()
                .unwrap_or(&activity.updated_at)
        }),
        progress: running.then_some(progress).flatten(),
        children: children
            .iter()
            .map(|c| Child {
                id: c.id.clone(),
                title: c.title.clone(),
                status: child_status(c),
            })
            .collect(),
        action,
        unread: !running && !input.read_ids.contains(&activity.id),
        conversation_id: None,
        settings_page: activity.settings_page.clone(),
        unreadable,
    }
}

/// Unreadable conversations by project, in first-seen order: the project's
/// name and its entries.
pub fn unreadable_groups(entries: &[Unreadable]) -> Vec<(&str, Vec<&Unreadable>)> {
    let mut groups: Vec<(&str, &str, Vec<&Unreadable>)> = Vec::new();
    for entry in entries {
        let key = if entry.project_id.is_empty() {
            entry.project_name.as_str()
        } else {
            entry.project_id.as_str()
        };
        match groups.iter_mut().find(|g| g.0 == key) {
            Some(group) => group.2.push(entry),
            None => {
                let name = [entry.project_name.as_str(), entry.project_id.as_str()]
                    .into_iter()
                    .find(|s| !s.is_empty())
                    .unwrap_or("Unknown project");
                groups.push((key, name, vec![entry]));
            }
        }
    }
    groups.into_iter().map(|(_, name, e)| (name, e)).collect()
}

/// The error every entry shares, so it shows once.
pub fn shared_error(entries: &[Unreadable]) -> Option<&str> {
    let first = entries.first()?;
    (entries.len() > 1 && entries.iter().all(|e| e.error == first.error))
        .then_some(first.error.as_str())
}

/// The delete confirmation's title, description and confirm label.
pub fn delete_copy(entries: &[Unreadable]) -> (String, String, String) {
    match entries {
        [entry] => {
            let name = if entry.title.is_empty() {
                &entry.id
            } else {
                &entry.title
            };
            (
                "Delete unreadable conversation?".into(),
                format!(
                    "Delete “{name}” and all its descendants? Stored messages and files will be permanently removed."
                ),
                "Delete".into(),
            )
        }
        _ => {
            let count = entries.len();
            (
                "Delete unreadable conversations?".into(),
                format!(
                    "Delete {count} unreadable conversations and all their descendants? Stored messages and files will be permanently removed."
                ),
                format!("Delete {count}"),
            )
        }
    }
}

/// "PPlied, aegira +1 more".
fn unreadable_context(entries: &[Unreadable]) -> String {
    let groups = unreadable_groups(entries);
    let shown = groups
        .iter()
        .take(2)
        .map(|g| g.0)
        .collect::<Vec<_>>()
        .join(", ");
    match groups.len() {
        0..=2 => shown,
        n => format!("{shown} +{} more", n - 2),
    }
}

/// Conversations that wait for the user, failed or were interrupted.
fn needs_you(input: &Input) -> Vec<NotificationItem> {
    input
        .conversations
        .iter()
        .filter(|c| c.parent_conversation_id.is_none())
        .filter_map(|conversation| {
            let (prefix, kind, source, title) = match Indicator::of(conversation) {
                Indicator::NeedsUser => {
                    let source = match conversation.pending_input.as_ref().map(|p| p.kind) {
                        Some(PendingKind::Approval) => Source::Approval,
                        Some(PendingKind::UserInput) => Source::Question,
                        Some(PendingKind::PlanReview) => Source::Plan,
                        Some(PendingKind::ConfigurationBlocked) => Source::Configuration,
                        None => Source::Conversation,
                    };
                    let title = conversation
                        .pending_input
                        .as_ref()
                        .map(|p| pending_input_title(&conversation.id, p))
                        .unwrap_or_else(|| "Needs your attention".to_string());
                    ("attention", Kind::Attention, source, title)
                }
                Indicator::Error => (
                    "failed",
                    Kind::Failed,
                    Source::Conversation,
                    "Agent failed".to_string(),
                ),
                Indicator::Aborted => (
                    "failed",
                    Kind::Failed,
                    Source::Conversation,
                    "Agent interrupted".to_string(),
                ),
                _ if input.unseen.contains(&conversation.id) => (
                    "finished",
                    Kind::Succeeded,
                    Source::Conversation,
                    "Agent finished".to_string(),
                ),
                _ => return None,
            };
            let id = format!("{prefix}:{}", conversation.id);
            let project = (Some(conversation.project_id.as_str()) != input.active_project_id)
                .then(|| input.project_names.get(&conversation.project_id))
                .flatten();
            Some(NotificationItem {
                unread: !input.read_ids.contains(&id),
                id,
                kind,
                source,
                title,
                context: project
                    .into_iter()
                    .map(String::as_str)
                    .chain([conversation.title.as_str()])
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · "),
                detail: None,
                at_ms: millis(&conversation.updated_at),
                progress: None,
                children: Vec::new(),
                action: Some(Action::Open),
                conversation_id: Some(conversation.id.clone()),
                needs_attention: kind != Kind::Succeeded,
                settings_page: None,
                unreadable: Vec::new(),
            })
        })
        .collect()
}

/// Needs attention first, then running, then finished; newest first.
pub fn build(input: &Input) -> Vec<NotificationItem> {
    let ids: HashSet<&str> = input.activities.iter().map(|a| a.id.as_str()).collect();
    let mut children: HashMap<&str, Vec<&Activity>> = HashMap::new();
    for activity in input.activities {
        if let Some(parent) = activity.parent_id.as_deref().filter(|p| ids.contains(p)) {
            children.entry(parent).or_default().push(activity);
        }
    }
    let mut items = needs_you(input);
    items.extend(
        input
            .activities
            .iter()
            // Children appear only under their parent, never at the top level.
            .filter(|a| a.parent_id.is_none())
            .map(|a| {
                let own = children
                    .get(a.id.as_str())
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                activity_item(a, own, input)
            }),
    );
    items.sort_by(|a, b| a.rank().cmp(&b.rank()).then(b.at_ms.cmp(&a.at_ms)));
    items
}

/// Elapsed for running work, otherwise how long ago the item happened.
pub fn notification_time(item: &NotificationItem, now_ms: i64) -> String {
    let seconds = ((now_ms - item.at_ms) / 1000).max(0);
    if item.kind == Kind::Running {
        return if seconds < 60 {
            format!("{seconds}s")
        } else {
            format!("{}m {}s", seconds / 60, seconds % 60)
        };
    }
    match seconds {
        0..=59 => "now".to_string(),
        60..=3599 => format!("{}m", seconds / 60),
        3600..=86_399 => format!("{}h", seconds / 3600),
        _ => format!("{}d", seconds / 86_400),
    }
}

#[cfg(test)]
#[path = "tests/notifications.rs"]
mod tests;
