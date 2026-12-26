//! What the attention island and the transcript marker show: the island's
//! state with its timers, the reviews behind the risk lines, and the rows
//! (the web's `attention-island-state.svelte.ts` and
//! `attention-island-model.svelte.ts`).

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use gpui::{App, Context, Entity, Subscription, Task};
use nerve_client::Client;
use nerve_client::contracts::operations::ConfigurationReview;
use nerve_client::contracts::{
    Activity, ActivityStatus, ConfigurationReviewDetail, ConfigurationReviewTarget,
    ConversationSummaryPendingInputVariant0Kind as PendingKind,
};
use nerve_ui::prelude::IconName;

use super::config::Attention;
use super::entries::{Entry, Group, kind_label};
use super::inbox::Inbox;
use super::island::{Arrival, IslandState};
use crate::activity::Indicator;
use crate::hub::Hub;
use crate::notifications::is_running;
use crate::relative_time::{RelativeStyle, relative_time_label};
use crate::review::target::icon;

const ARRIVAL: Duration = Duration::from_millis(4000);
const ARRIVAL_AFTER_HOVER: Duration = Duration::from_millis(2000);
/// Work shorter than this never takes the line.
const WORK_LINE_DELAY: Duration = Duration::from_millis(400);

/// One configuration item waiting for the user's trust.
#[derive(Clone)]
pub struct TrustRow {
    pub key: String,
    pub name: String,
    /// "Sub-agent profile", "Skill".
    pub kind_label: String,
    pub scope_label: &'static str,
    pub icon: IconName,
    /// The first broad item's short form: "Runs without asking".
    pub risk: Option<String>,
    /// "changed 2m ago", "added just now".
    pub changed: Option<String>,
}

/// One conversation waiting for the user's answer.
#[derive(Clone)]
pub struct ConversationRow {
    pub conversation_id: String,
    pub title: String,
    pub project: Option<String>,
    /// "asks a question", "waits for your approval".
    pub waits: &'static str,
    pub time: String,
    pub icon: IconName,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WorkStatus {
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

/// Long-running work: file operations, maintenance.
#[derive(Clone)]
pub struct WorkRow {
    pub key: String,
    pub title: String,
    pub detail: Option<String>,
    pub status: WorkStatus,
    pub progress: Option<(f64, f64)>,
    pub cancellable: bool,
    pub icon: IconName,
}

pub enum ArrivalRow {
    Trust(TrustRow),
    Conversation(ConversationRow),
    Work(WorkRow),
}

/// Work the island announces: what the user started and waits on.
fn is_island_work(activity: &Activity) -> bool {
    activity.parent_id.is_none()
        && (activity.kind.starts_with("files.") || activity.kind.starts_with("maintenance."))
}

fn work_row(activity: &Activity) -> WorkRow {
    let status = match activity.status {
        ActivityStatus::Queued | ActivityStatus::Running => WorkStatus::Running,
        ActivityStatus::Succeeded => WorkStatus::Succeeded,
        ActivityStatus::Cancelled => WorkStatus::Cancelled,
        ActivityStatus::Failed | ActivityStatus::Interrupted => WorkStatus::Failed,
    };
    // File work names its outcome itself; daemon work keeps its title.
    let title = if status == WorkStatus::Running || activity.kind.starts_with("files.") {
        activity.title.clone()
    } else {
        let outcome = match status {
            WorkStatus::Succeeded => "finished",
            WorkStatus::Cancelled => "cancelled",
            _ => "failed",
        };
        format!("{} {outcome}", activity.title)
    };
    let detail = match status {
        WorkStatus::Failed => activity
            .error
            .as_ref()
            .map(|e| e.message.clone())
            .or_else(|| activity.message.clone()),
        WorkStatus::Running => activity.message.clone().or_else(|| activity.phase.clone()),
        _ => None,
    };
    WorkRow {
        key: activity.id.clone(),
        title,
        detail,
        status,
        progress: activity.progress.as_ref().map(|p| (p.completed, p.total)),
        cancellable: status == WorkStatus::Running && activity.actions.cancel,
        icon: match activity.kind.as_str() {
            "files.copy" => IconName::Copy,
            "files.move" => IconName::FolderInput,
            kind if kind.starts_with("files.") => IconName::Trash2,
            _ => IconName::Wrench,
        },
    }
}

fn waits(kind: Option<PendingKind>) -> &'static str {
    match kind {
        Some(PendingKind::UserInput) => "asks a question",
        Some(PendingKind::Approval | PendingKind::ConfigurationBlocked) => {
            "waits for your approval"
        }
        Some(PendingKind::PlanReview) => "has a plan for you to review",
        None => "needs your attention",
    }
}

#[derive(Default)]
struct Work {
    shown: bool,
    /// Pending until the line may show.
    _timer: Option<Task<()>>,
}

pub struct IslandModel {
    hub: Entity<Hub>,
    client: Client,
    attention: Entity<Attention>,
    inbox: Entity<Inbox>,
    state: IslandState,
    /// Review summaries by entry key; a failed read leaves no risk line.
    reviews: HashMap<String, ConfigurationReviewDetail>,
    reading: HashSet<String>,
    read_at: u64,
    /// The waiting conversations as last shown: (id, title, updated).
    waiting: Vec<(String, String, String)>,
    hovered: bool,
    timer: Option<Task<()>>,
    work: HashMap<String, Work>,
    work_baselined: bool,
    _subscriptions: Vec<Subscription>,
}

impl IslandModel {
    pub fn new(
        hub: Entity<Hub>,
        client: Client,
        attention: Entity<Attention>,
        inbox: Entity<Inbox>,
        index: Entity<crate::project_index::ProjectIndex>,
        open: Entity<crate::open_tabs::OpenTabs>,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![
            cx.observe(&attention, |this, _, cx| this.observe_trust(cx)),
            cx.observe(&inbox, |this, _, cx| {
                this.observe_work(cx);
                cx.notify();
            }),
            cx.observe(&index, |this, _, cx| this.observe_conversations(cx)),
            cx.subscribe(
                &index,
                |this, _, _: &crate::project_index::ConversationsChanged, cx| {
                    this.observe_conversations(cx)
                },
            ),
            cx.observe(&open, |this, _, cx| this.observe_conversations(cx)),
        ];
        Self {
            hub,
            client,
            attention,
            inbox,
            state: IslandState::default(),
            reviews: HashMap::new(),
            reading: HashSet::new(),
            read_at: 0,
            waiting: Vec::new(),
            hovered: false,
            timer: None,
            work: HashMap::new(),
            work_baselined: false,
            _subscriptions: subscriptions,
        }
    }

    pub fn state(&self) -> &IslandState {
        &self.state
    }

    fn trust_entries(&self, cx: &App) -> Vec<Entry> {
        let mut entries = self.attention.read(cx).entries();
        entries.retain(|e| e.group == Group::Review);
        entries
    }

    pub fn trust_count(&self, cx: &App) -> usize {
        self.trust_entries(cx).len()
    }

    pub fn trust_rows(&self, cx: &App) -> Vec<TrustRow> {
        let now = crate::relative_time::now_ms();
        self.trust_entries(cx)
            .into_iter()
            .map(|entry| {
                let review = self.reviews.get(&entry.key);
                let changed = review.map(|review| {
                    let verb = if review.changed_since_decision {
                        "changed"
                    } else {
                        "added"
                    };
                    let time =
                        relative_time_label(review.changed_at.as_deref(), RelativeStyle::Long, now);
                    format!("{verb} {time}").trim().to_string()
                });
                TrustRow {
                    name: review.map_or_else(|| entry.id.clone(), |r| r.name.clone()),
                    kind_label: review.map_or_else(
                        || kind_label(entry.kind).to_string(),
                        |r| r.kind_label.clone(),
                    ),
                    scope_label: entry.scope.label(),
                    icon: icon(entry.review_target(None).kind),
                    risk: review
                        .and_then(|r| r.items.iter().find(|i| i.broad))
                        .map(|i| i.short.clone()),
                    changed,
                    key: entry.key,
                }
            })
            .collect()
    }

    pub fn conversation_rows(&self, cx: &App) -> Vec<ConversationRow> {
        let index = self.hub.read(cx).index.read(cx);
        let now = crate::relative_time::now_ms();
        let mut waiting: Vec<_> = index
            .all_conversations(cx)
            .filter(|c| {
                c.parent_conversation_id.is_none() && Indicator::of(c) == Indicator::NeedsUser
            })
            .collect();
        waiting.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        waiting
            .into_iter()
            .map(|c| {
                let kind = c.pending_input.as_ref().map(|p| p.kind);
                ConversationRow {
                    conversation_id: c.id.clone(),
                    title: if c.title.is_empty() {
                        "Untitled conversation".into()
                    } else {
                        c.title.clone()
                    },
                    project: index.project(&c.project_id).map(|p| p.name.clone()),
                    waits: waits(kind),
                    time: relative_time_label(Some(&c.updated_at), RelativeStyle::Long, now),
                    icon: match kind {
                        Some(PendingKind::Approval | PendingKind::ConfigurationBlocked) => {
                            IconName::ShieldQuestionMark
                        }
                        _ => IconName::MessageCircleQuestion,
                    },
                }
            })
            .collect()
    }

    fn work_activities<'a>(&self, cx: &'a App) -> impl Iterator<Item = &'a Activity> {
        self.inbox
            .read(cx)
            .activities()
            .iter()
            .filter(|a| is_island_work(a))
    }

    pub fn running_work(&self, cx: &App) -> Vec<WorkRow> {
        self.work_activities(cx)
            .filter(|a| is_running(a))
            .map(work_row)
            .collect()
    }

    /// Finished since the list was last folded.
    pub fn finished_work(&self, cx: &App) -> Vec<WorkRow> {
        self.work_activities(cx)
            .filter(|a| !is_running(a) && self.state.recent_work.contains(&a.id))
            .map(work_row)
            .collect()
    }

    /// The item the island shows on one line, while it arrives.
    pub fn arrival(&self, cx: &App) -> Option<ArrivalRow> {
        match self.state.arrival.as_ref()? {
            Arrival::Trust(key) => self
                .trust_rows(cx)
                .into_iter()
                .find(|r| r.key == *key)
                .map(ArrivalRow::Trust),
            Arrival::Conversation(key) => self
                .conversation_rows(cx)
                .into_iter()
                .find(|r| r.conversation_id == *key)
                .map(ArrivalRow::Conversation),
            Arrival::Work { key, .. } => self
                .work_activities(cx)
                .find(|a| a.id == *key)
                .map(|a| ArrivalRow::Work(work_row(a))),
        }
    }

    /// Whether the island replaces the bell; the open list shows over the
    /// plain bell.
    pub fn shown(&self, cx: &App) -> bool {
        !self.inbox.read(cx).is_open()
            && self.state.shown(
                self.trust_count(cx),
                self.conversation_rows(cx).len(),
                self.running_work(cx).len(),
            )
    }

    /// Applies a transition and arms the arrival's timer.
    fn apply(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut IslandState)) {
        let mut next = self.state.clone();
        change(&mut next);
        if next == self.state {
            return;
        }
        let arrived = next.phase == super::island::Phase::Arrival
            && (self.state.phase != next.phase || self.state.arrival != next.arrival);
        self.state = next;
        if self.state.phase != super::island::Phase::Arrival {
            self.timer = None;
            // The line is gone, so it cannot report the pointer leaving.
            self.hovered = false;
        } else if arrived {
            self.arm(ARRIVAL, cx);
        }
        cx.notify();
    }

    fn arm(&mut self, delay: Duration, cx: &mut Context<Self>) {
        self.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| {
                if !this.hovered {
                    this.apply(cx, IslandState::settle);
                }
            });
        }));
    }

    /// Hover holds an arrival; leaving lets it settle shortly after.
    pub fn hover(&mut self, hovered: bool, cx: &mut Context<Self>) {
        self.hovered = hovered;
        if !hovered && self.state.phase == super::island::Phase::Arrival {
            self.arm(ARRIVAL_AFTER_HOVER, cx);
        }
    }

    pub fn expand(&mut self, cx: &mut Context<Self>) {
        self.apply(cx, IslandState::expand);
    }

    pub fn collapse(&mut self, cx: &mut Context<Self>) {
        self.apply(cx, IslandState::collapse);
    }

    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.apply(cx, IslandState::dismiss);
    }

    pub fn later(&mut self, cx: &mut Context<Self>) {
        self.apply(cx, IslandState::later);
    }

    /// Opens the review dialog on every waiting item, from `key`.
    pub fn review(&mut self, key: Option<&str>, cx: &mut Context<Self>) {
        let entries = self.trust_entries(cx);
        let project = self.attention.read(cx).project_id().map(str::to_string);
        let targets: Vec<ConfigurationReviewTarget> = entries
            .iter()
            .map(|e| e.review_target(project.as_deref()))
            .collect();
        let start = key
            .and_then(|key| entries.iter().position(|e| e.key == key))
            .unwrap_or(0);
        self.dismiss(cx);
        self.hub
            .update(cx, |hub, cx| hub.open_review(targets, start, cx));
    }

    fn observe_trust(&mut self, cx: &mut Context<Self>) {
        let (loaded, project, reads) = {
            let attention = self.attention.read(cx);
            (
                attention.is_loaded(),
                attention.project_id().map(str::to_string),
                attention.reads(),
            )
        };
        let entries = self.trust_entries(cx);
        if loaded {
            let keys: Vec<String> = entries.iter().map(|e| e.key.clone()).collect();
            let scope = project.clone().unwrap_or_default();
            self.apply(cx, |state| state.observe_trust(&scope, &keys));
            if reads != self.read_at {
                self.read_at = reads;
                self.read_reviews(&entries, project.as_deref(), cx);
            }
        }
        self.prune(cx);
        cx.notify();
    }

    /// Reads each waiting item's review for its risk line and time; the
    /// previous one stays until the new one arrives.
    fn read_reviews(&mut self, entries: &[Entry], project: Option<&str>, cx: &mut Context<Self>) {
        self.reviews
            .retain(|key, _| entries.iter().any(|e| e.key == *key));
        for entry in entries {
            if !self.reading.insert(entry.key.clone()) {
                continue;
            }
            let client = self.client.clone();
            let target = entry.review_target(project);
            let key = entry.key.clone();
            cx.spawn(async move |this, cx| {
                let result = client.request::<ConfigurationReview>(&target).await;
                let _ = this.update(cx, |this, cx| {
                    this.reading.remove(&key);
                    if let Ok(review) = result
                        && this.reviews.get(&key) != Some(&review)
                    {
                        this.reviews.insert(key, review);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    fn observe_conversations(&mut self, cx: &mut Context<Self>) {
        let (waiting, baseline, open) = {
            let hub = self.hub.read(cx);
            let index = hub.index.read(cx);
            // The first read waits for every project's list, so what was
            // already waiting at startup stays quiet.
            let loaded = !index.projects().is_empty()
                && index.projects().iter().all(|p| index.list(&p.id).is_some());
            let waiting: Vec<(String, String, String)> = self
                .conversation_rows(cx)
                .into_iter()
                .map(|r| (r.conversation_id, r.title, r.time))
                .collect();
            (
                waiting,
                loaded,
                hub.active_conversation(cx).map(str::to_string),
            )
        };
        if baseline {
            let items: Vec<(String, String)> = waiting
                .iter()
                .map(|(id, ..)| (id.clone(), id.clone()))
                .collect();
            self.apply(cx, |state| {
                state.observe_conversations(&items, open.as_deref())
            });
        }
        // Most index changes are not about waiting; those draw nothing here.
        if self.waiting != waiting {
            self.waiting = waiting;
            self.prune(cx);
            cx.notify();
        }
    }

    /// Work still running after a short delay arrives on one line; its
    /// outcome arrives when its line showed or when it failed. What already
    /// ran at the first read is quiet.
    fn observe_work(&mut self, cx: &mut Context<Self>) {
        let entries: Vec<(String, bool, bool)> = self
            .work_activities(cx)
            .map(|a| {
                let failed = matches!(
                    a.status,
                    ActivityStatus::Failed | ActivityStatus::Interrupted
                );
                (a.id.clone(), is_running(a), failed)
            })
            .collect();
        if !self.work_baselined {
            self.work_baselined = true;
            for (id, running, _) in entries {
                if running {
                    self.work.insert(
                        id,
                        Work {
                            shown: true,
                            _timer: None,
                        },
                    );
                }
            }
            return;
        }
        self.work
            .retain(|id, _| entries.iter().any(|(e, ..)| e == id));
        for (id, running, failed) in entries {
            if running {
                if self.work.contains_key(&id) {
                    continue;
                }
                let key = id.clone();
                let timer = cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(WORK_LINE_DELAY).await;
                    let _ = this.update(cx, |this, cx| {
                        if let Some(work) = this.work.get_mut(&key) {
                            work.shown = true;
                            this.apply(cx, |state| state.arrive_work(&key, false));
                        }
                    });
                });
                self.work.insert(
                    id,
                    Work {
                        shown: false,
                        _timer: Some(timer),
                    },
                );
                continue;
            }
            if let Some(tracked) = self.work.remove(&id)
                && (tracked.shown || failed)
            {
                self.apply(cx, |state| state.arrive_work(&id, true));
            }
        }
        self.prune(cx);
    }

    /// Drops what no longer waits.
    fn prune(&mut self, cx: &mut Context<Self>) {
        let trust: HashSet<String> = self.trust_entries(cx).into_iter().map(|e| e.key).collect();
        let conversations: HashSet<String> = self
            .conversation_rows(cx)
            .into_iter()
            .map(|r| r.conversation_id)
            .collect();
        let work: HashSet<String> = self.work_activities(cx).map(|a| a.id.clone()).collect();
        self.apply(cx, |state| state.prune(&trust, &conversations, &work));
    }
}
