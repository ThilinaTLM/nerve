//! What the notifications bell lists, derived from the daemon's activities
//! and the conversations that need the user (the web app's
//! `presentation/activity/notifications.ts` and `needs-you.ts`).

use std::collections::{HashMap, HashSet};

use chrono::DateTime;
use nerve_client::contracts::{
    Activity, ActivityStatus, ConversationSummary,
    ConversationSummaryPendingInputVariant0Kind as PendingKind,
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

    /// An activity the daemon tracks (as opposed to a conversation entry).
    pub fn is_activity(&self) -> bool {
        self.conversation_id.is_none()
    }
}

pub struct Input<'a> {
    pub activities: &'a [Activity],
    /// Root conversations of every project.
    pub conversations: &'a [&'a ConversationSummary],
    pub project_names: &'a HashMap<String, String>,
    pub active_project_id: Option<&'a str>,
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
    let context = [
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
    .join(" · ");
    let progress = activity
        .progress
        .map(|p| (p.completed, p.total))
        .or_else(|| {
            (!children.is_empty()).then_some((finished_children as f64, children.len() as f64))
        });
    let action = if running && activity.actions.cancel {
        Some(Action::Stop)
    } else if activity.actions.retry {
        Some(Action::Retry)
    } else {
        None
    };
    NotificationItem {
        id: activity.id.clone(),
        source: source_of(&activity.kind),
        needs_attention: activity.notice == Some(true)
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
        detail: is_failure(activity)
            .then(|| {
                activity
                    .error
                    .as_ref()
                    .map(|e| e.message.clone())
                    .or_else(|| activity.message.clone())
            })
            .flatten(),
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
                needs_attention: true,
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
mod tests {
    use super::*;
    use serde_json::json;

    fn activity(id: &str, status: &str, extra: serde_json::Value) -> Activity {
        let mut base = json!({
            "id": id, "kind": "git.push", "title": format!("Title {id}"), "status": status,
            "revision": 1, "actions": {"cancel": false, "retry": false},
            "startedAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:00:10.000Z",
        });
        base.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::from_value(base).expect("activity")
    }

    fn conversation(id: &str, status: &str, extra: serde_json::Value) -> ConversationSummary {
        let mut base = json!({
            "id": id, "projectId": "proj_1", "title": format!("Chat {id}"), "status": status,
            "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:01:00.000Z",
            "childCount": 0, "paused": false, "pendingWork": false, "references": [],
            "pendingInput": null, "completedAt": null, "pinnedAt": null,
            "statusClearedAt": null, "lastUserMessageAt": null, "lastParentPromptAt": null,
            "parentConversationId": null, "parentToolCallId": null,
        });
        base.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::from_value(base).expect("summary")
    }

    fn items(
        activities: &[Activity],
        conversations: &[ConversationSummary],
        read: &[&str],
    ) -> Vec<NotificationItem> {
        let refs: Vec<_> = conversations.iter().collect();
        let names = HashMap::from([("proj_2".to_string(), "Other".to_string())]);
        let read: HashSet<String> = read.iter().map(|s| s.to_string()).collect();
        build(&Input {
            activities,
            conversations: &refs,
            project_names: &names,
            active_project_id: Some("proj_1"),
            read_ids: &read,
        })
    }

    #[test]
    fn ranks_attention_then_running_then_finished_newest_first() {
        let activities = [
            activity(
                "old",
                "succeeded",
                json!({"finishedAt": "2026-01-01T00:00:20.000Z"}),
            ),
            activity(
                "new",
                "failed",
                json!({"finishedAt": "2026-01-01T00:00:50.000Z"}),
            ),
            activity("run", "running", json!({})),
        ];
        let waiting = conversation("c1", "waiting", json!({}));
        let list = items(&activities, &[waiting], &[]);
        let ids: Vec<_> = list.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["attention:c1", "run", "new", "old"]);
    }

    #[test]
    fn notices_and_settings_failures_list_under_attention() {
        let activities = [
            activity("run", "running", json!({})),
            activity("note", "succeeded", json!({"notice": true})),
        ];
        let list = items(&activities, &[], &[]);
        assert_eq!(list[0].id, "note");
        assert_eq!(list[0].rank(), 0);
    }

    #[test]
    fn children_group_under_their_parent() {
        let activities = [
            activity("parent", "running", json!({})),
            activity("a", "succeeded", json!({"parentId": "parent"})),
            activity("b", "running", json!({"parentId": "parent"})),
            activity("orphan", "running", json!({"parentId": "gone"})),
        ];
        let list = items(&activities, &[], &[]);
        // The orphan has a parent id, so it never lists at the top level either.
        assert_eq!(list.len(), 1);
        let parent = &list[0];
        assert_eq!(parent.children.len(), 2);
        assert_eq!(parent.children[0].status, ChildStatus::Done);
        assert_eq!(parent.progress, Some((1.0, 2.0)));
        assert_eq!(parent.context, "1 of 2");
    }

    #[test]
    fn conversations_needing_the_user_become_items() {
        let pending = json!({"pendingInput": {
            "conversationId": "c1", "conversationTitle": "Chat c1",
            "kind": "approval", "toolCallId": "t1",
        }});
        let conversations = [
            conversation("c1", "waiting", pending),
            conversation("c2", "failed", json!({"projectId": "proj_2"})),
            conversation(
                "c3",
                "idle",
                json!({"pendingWork": false, "status": "interrupted"}),
            ),
            conversation("c4", "running", json!({})),
            conversation("c5", "idle", json!({})),
        ];
        let list = items(&[], &conversations, &["failed:c2"]);
        let by_id = |id: &str| list.iter().find(|i| i.id == id).expect(id);
        assert_eq!(list.len(), 3);
        let c1 = by_id("attention:c1");
        assert_eq!(c1.title, "Approval needed");
        assert_eq!(c1.source, Source::Approval);
        assert_eq!(c1.context, "Chat c1");
        assert_eq!(c1.action, Some(Action::Open));
        assert!(c1.unread);
        let c2 = by_id("failed:c2");
        assert_eq!(c2.title, "Agent failed");
        assert_eq!(c2.context, "Other · Chat c2");
        assert!(!c2.unread);
        assert_eq!(by_id("failed:c3").title, "Agent interrupted");
    }

    #[test]
    fn activity_context_and_actions() {
        let activities = [activity(
            "push",
            "failed",
            json!({
                "title": "Push api", "actions": {"cancel": false, "retry": true},
                "scope": {"projectId": "proj_2", "projectName": "Other", "repositoryPath": "/src/api"},
                "error": {"message": "rejected"},
            }),
        )];
        let item = &items(&activities, &[], &[])[0];
        // "api" is already in the title.
        assert_eq!(item.context, "Other");
        assert_eq!(item.detail.as_deref(), Some("rejected"));
        assert_eq!(item.action, Some(Action::Retry));
        assert_eq!(item.kind, Kind::Failed);
        assert!(item.unread);
    }

    #[test]
    fn time_is_elapsed_while_running_and_age_after() {
        let mut item = items(&[activity("a", "running", json!({}))], &[], &[]).remove(0);
        let start = item.at_ms;
        assert_eq!(notification_time(&item, start + 75_000), "1m 15s");
        item.kind = Kind::Succeeded;
        assert_eq!(notification_time(&item, start + 30_000), "now");
        assert_eq!(notification_time(&item, start + 600_000), "10m");
        assert_eq!(notification_time(&item, start + 7_200_000), "2h");
        assert_eq!(notification_time(&item, start + 3 * 86_400_000), "3d");
    }
}
