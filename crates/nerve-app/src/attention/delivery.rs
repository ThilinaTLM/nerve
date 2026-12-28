//! Tells the user when an agent waits for them or finishes while they are not
//! looking: sounds, system notifications, mute and the daemon presence report.
//! The rules are in [`super::policy`].
//!
//! A model the Hub owns that needs no window: the window only reports focus
//! and input, and raises itself on [`Clicked`].

use std::collections::HashMap;
use std::time::Duration;
use web_time::Instant;

use futures::StreamExt as _;
use gpui::{App, Context, Entity, EventEmitter, Subscription, Task};
use nerve_client::Client;
use nerve_client::contracts::operations::{AccessPresenceReport, SettingsGet};
use nerve_client::contracts::{AccessPresenceReportParams, ConversationSummary};
use serde_json::{Value, json};

use super::policy::{
    Event, Kind, MUTE_DURATION, Observed, PRESENCE_IDLE, Presence, PresenceReporter,
    SOUND_COALESCE, SoundThrottle, Tracker, classify_presence, decide_delivery,
};
use super::system::{Notification, Notifier, Response, Responses};
use crate::hub::{Hub, HubEvent};
use crate::project_index::{ConversationsChanged, ProjectIndex};

/// Input idle detection needs a tick; becoming active is reported at once.
const IDLE_CHECK: Duration = Duration::from_secs(5);
/// Android shows and sounds its notifications as the user set it up there, also
/// over the app.
const PHONE: bool = cfg!(target_os = "android");
const TEST_TAG: &str = "nerve-test-notification";

/// The user clicked a system notification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clicked {
    /// (root conversation, the conversation to open); `None` for the test.
    pub open: Option<(String, String)>,
}

/// Where alerts go: the desktop, or a recorder in tests.
pub(crate) trait Alerts {
    fn show(&mut self, notification: Notification, cx: &mut App);
    fn withdraw(&mut self, tag: &str, cx: &mut App);
    fn play(&mut self, tone: &str);
    /// Sets the count on the app icon.
    fn count(&mut self, count: u32, cx: &mut App);
    /// The app quits: takes the count off.
    fn close(&mut self);
}

/// The real desktop. The notifier starts with the first notification.
struct Desktop {
    notifier: Option<Notifier>,
    responses: futures::channel::mpsc::UnboundedSender<Response>,
}

impl Desktop {
    fn notifier(&mut self, cx: &mut App) -> &mut Notifier {
        let responses = self.responses.clone();
        self.notifier
            .get_or_insert_with(|| Notifier::new(responses, cx))
    }
}

impl Alerts for Desktop {
    fn show(&mut self, notification: Notification, cx: &mut App) {
        self.notifier(cx).show(notification, cx);
    }

    fn withdraw(&mut self, tag: &str, cx: &mut App) {
        if let Some(notifier) = &mut self.notifier {
            notifier.withdraw(tag, cx);
        }
    }

    fn play(&mut self, tone: &str) {
        super::sounds::play(tone);
    }

    fn count(&mut self, count: u32, cx: &mut App) {
        self.notifier(cx).count(count, cx);
    }

    fn close(&mut self) {
        if let Some(notifier) = &mut self.notifier {
            notifier.close();
        }
    }
}

/// A notification on screen.
struct Posted {
    /// The sub-agent or root to open.
    target: String,
    /// The pending request it asks about.
    request: Option<String>,
}

pub struct Delivery {
    hub: Entity<Hub>,
    workbench: Client,
    alerts: Box<dyn Alerts>,
    tracker: Tracker,
    /// By tag: the root conversation's id, or [`TEST_TAG`].
    posted: HashMap<String, Posted>,
    index: Entity<ProjectIndex>,
    /// Every project's conversations were listed since the daemon connected;
    /// until then, and while it is gone, how many wait is unknown.
    listed: bool,
    /// The count on the app icon.
    badge: u32,
    /// The app's window has the focus.
    focused: bool,
    last_input: Instant,
    /// When the mute ends; this app only.
    muted_until: Option<chrono::DateTime<chrono::Local>>,
    unmute: Option<Task<()>>,
    throttle: SoundThrottle,
    pending_sounds: Vec<Kind>,
    sound_timer: Option<Task<()>>,
    /// The `notifications` settings.
    settings: Value,
    reporter: PresenceReporter,
    _tick: Task<()>,
    _responses: Task<()>,
    _subscription: Subscription,
    _counted: [Subscription; 3],
}

impl EventEmitter<Clicked> for Delivery {}

fn defaults() -> Value {
    json!({
        "systemEnabled": true,
        "soundsEnabled": true,
        "events": {
            "question": "bell",
            "planReview": "chime",
            "approval": "bell",
            "completed": "success",
            "failed": "alert",
        },
    })
}

/// The Electron app's limits on notification text.
fn truncate(text: &str, max: usize) -> String {
    let text = text.trim();
    match text.char_indices().nth(max) {
        None => text.to_string(),
        Some(_) => {
            let mut cut: String = text.chars().take(max - 1).collect();
            cut.push('…');
            cut
        }
    }
}

impl Delivery {
    pub fn new(
        hub: Entity<Hub>,
        workbench: Client,
        index: Entity<ProjectIndex>,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscription = cx.subscribe(&hub, |this, _, event, cx| match event {
            HubEvent::WorkbenchConnected => {
                this.load_settings(cx);
                this.report_presence(true, cx);
            }
            HubEvent::WorkbenchNotice { event_type, data } if event_type == "settings.updated" => {
                this.use_settings(&data["settings"]);
            }
            _ => {}
        });
        let counted = [
            cx.subscribe(&index, |this, _, _: &ConversationsChanged, cx| {
                this.update_badge(cx)
            }),
            // A removed project takes its conversations along.
            cx.observe(&index, |this, _, cx| this.update_badge(cx)),
            cx.on_app_quit(|this, _| {
                this.alerts.close();
                async {}
            }),
        ];
        let tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(IDLE_CHECK).await;
                if this
                    .update(cx, |this, cx| this.report_presence(false, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        let (sender, mut responses): (_, Responses) = futures::channel::mpsc::unbounded();
        let responses = cx.spawn(async move |this, cx| {
            while let Some(response) = responses.next().await {
                if this
                    .update(cx, |this, cx| this.respond(response, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        // Tests must not reach the user's notification service or speakers.
        #[cfg(not(test))]
        let alerts: Box<dyn Alerts> = Box::new(Desktop {
            notifier: None,
            responses: sender,
        });
        #[cfg(test)]
        let alerts: Box<dyn Alerts> = {
            let _ = Desktop {
                notifier: None,
                responses: sender,
            };
            Box::new(tests::Silent)
        };
        let this = Self {
            hub,
            workbench,
            alerts,
            tracker: Tracker::default(),
            posted: HashMap::new(),
            index,
            listed: false,
            badge: 0,
            focused: false,
            last_input: cx.background_executor().now(),
            muted_until: None,
            unmute: None,
            throttle: SoundThrottle::default(),
            pending_sounds: Vec::new(),
            sound_timer: None,
            settings: defaults(),
            reporter: PresenceReporter::default(),
            _tick: tick,
            _responses: responses,
            _subscription: subscription,
            _counted: counted,
        };
        // The workbench channel may already be connected.
        this.load_settings(cx);
        this
    }

    fn load_settings(&self, cx: &mut Context<Self>) {
        let workbench = self.workbench.clone();
        cx.spawn(async move |this, cx| {
            match workbench.request_json::<SettingsGet>(json!({})).await {
                Ok(settings) => {
                    let _ = this.update(cx, |this, _| this.use_settings(&settings));
                }
                Err(e) => tracing::debug!("settings.get: {e}"),
            }
        })
        .detach();
    }

    fn use_settings(&mut self, settings: &Value) {
        if settings["notifications"].is_object() {
            self.settings = settings["notifications"].clone();
        }
    }

    // ---------- the baseline ----------

    /// Records a loaded conversation list without alerting.
    pub fn seed(&mut self, rows: &[ConversationSummary], cx: &mut Context<Self>) {
        self.tracker.seed(rows);
        for row in rows {
            self.settle(row, cx);
        }
    }

    /// The connection dropped: what is loaded next is a new baseline.
    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.tracker.reset();
        self.listed = false;
        self.update_badge(cx);
    }

    /// Every project's conversations are listed.
    pub fn listed(&mut self, cx: &mut Context<Self>) {
        self.listed = true;
        self.update_badge(cx);
    }

    /// The app icon counts the conversations waiting for input, in every
    /// project; muting does not change it.
    fn update_badge(&mut self, cx: &mut Context<Self>) {
        let waiting = if self.listed {
            // Only known projects: one removed while the daemon was away
            // keeps its list.
            let index = self.index.read(cx);
            index
                .projects()
                .iter()
                .flat_map(|p| index.conversations(&p.id, cx))
                .filter(|c| c.pending_input.is_some())
                .count()
        } else {
            0
        };
        let waiting = u32::try_from(waiting).unwrap_or(u32::MAX);
        if waiting != self.badge {
            self.badge = waiting;
            self.alerts.count(waiting, cx);
        }
    }

    /// The Stop request did not reach the daemon: the run's end is news.
    pub fn stop_failed(&mut self, conversation_id: &str) {
        self.tracker.stop_failed(conversation_id);
    }

    pub fn forget(&mut self, conversation_id: &str, cx: &mut Context<Self>) {
        self.tracker.forget(conversation_id);
        self.withdraw(conversation_id, cx);
    }

    pub fn note_stop(&mut self, conversation_id: &str, cx: &mut Context<Self>) {
        self.tracker
            .note_stop(conversation_id, cx.background_executor().now());
    }

    // ---------- edges ----------

    /// Takes a conversation's new summary; `viewing` is whether the active
    /// tab shows it. Returns whether a result in it counts as seen: the user
    /// watched it arrive, or stopped it.
    pub fn observe(
        &mut self,
        summary: &ConversationSummary,
        viewing: bool,
        project_name: Option<&str>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.settle(summary, cx);
        let observed = self
            .tracker
            .observe(summary, cx.background_executor().now());
        let presence = self.presence(viewing, cx);
        if let Observed::Edge(kind) = observed {
            self.deliver(Event::new(kind, summary, project_name), presence, cx);
        }
        presence == Presence::Watching || observed == Observed::Stopped
    }

    fn deliver(&mut self, event: Event, presence: Presence, cx: &mut Context<Self>) {
        let decision = decide_delivery(presence, self.muted(), PHONE);
        let system = decision.system && self.settings["systemEnabled"] != false;
        if decision.sound && !(PHONE && system) {
            self.queue_sound(event.kind, cx);
        }
        if system {
            self.posted.insert(
                event.conversation_id.clone(),
                Posted {
                    target: event.target,
                    request: event.request,
                },
            );
            self.alerts.show(
                Notification {
                    tag: event.conversation_id,
                    title: truncate(&event.title, 120),
                    body: truncate(&event.body, 280),
                    urgent: event.kind != Kind::Finished,
                },
                cx,
            );
        }
    }

    /// Withdraws the conversation's request notification once it was answered.
    fn settle(&mut self, summary: &ConversationSummary, cx: &mut Context<Self>) {
        let answered = self.posted.get(&summary.id).is_some_and(|posted| {
            posted.request.as_ref().is_some_and(|request| {
                summary
                    .pending_input
                    .as_ref()
                    .is_none_or(|input| input.tool_call_id != *request)
            })
        });
        if answered {
            self.withdraw(&summary.id, cx);
        }
    }

    fn withdraw(&mut self, tag: &str, cx: &mut Context<Self>) {
        if self.posted.remove(tag).is_some() {
            self.alerts.withdraw(tag, cx);
        }
    }

    /// The conversation is on screen: its notification goes, if the user is
    /// there to see it.
    pub fn seen(&mut self, conversation_id: &str, cx: &mut Context<Self>) {
        if self.focused {
            self.withdraw(conversation_id, cx);
        }
    }

    fn respond(&mut self, response: Response, cx: &mut Context<Self>) {
        match response {
            Response::Clicked(tag) => {
                let Some(posted) = self.posted.remove(&tag) else {
                    return;
                };
                let open = (tag != TEST_TAG).then_some((tag, posted.target));
                cx.emit(Clicked { open });
            }
            Response::Failed(tag) => {
                self.posted.remove(&tag);
                if tag == TEST_TAG {
                    self.hub.update(cx, |hub, cx| {
                        hub.notify(
                            crate::notifications::Level::Error,
                            "Could not show the notification",
                            if PHONE {
                                "Allow notifications for Nerve in Android's settings."
                            } else {
                                "The desktop's notification service did not accept it."
                            },
                            cx,
                        )
                    });
                }
            }
        }
    }

    // ---------- sounds ----------

    fn queue_sound(&mut self, kind: Kind, cx: &mut Context<Self>) {
        self.pending_sounds.push(kind);
        if self.sound_timer.is_some() {
            return;
        }
        self.sound_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SOUND_COALESCE).await;
            let _ = this.update(cx, |this, cx| {
                this.sound_timer = None;
                // The first of the most urgent.
                let winner =
                    std::mem::take(&mut this.pending_sounds)
                        .into_iter()
                        .reduce(|best, next| {
                            if next.urgency() > best.urgency() {
                                next
                            } else {
                                best
                            }
                        });
                if let Some(kind) = winner
                    && this.throttle.try_acquire(cx.background_executor().now())
                {
                    this.play_for(kind);
                }
            });
        }));
    }

    fn play_for(&mut self, kind: Kind) {
        if self.settings["soundsEnabled"] == false {
            return;
        }
        if let Some(tone) = self.settings["events"][kind.sound_event()].as_str() {
            let tone = tone.to_string();
            self.alerts.play(&tone);
        }
    }

    /// Plays a tone of the picker, past the throttle.
    pub fn preview(&mut self, tone: &str) {
        self.alerts.play(tone);
    }

    /// A sample through the real path, as if the user were away.
    pub fn send_test(&mut self, cx: &mut Context<Self>) {
        if self.muted() {
            return;
        }
        let system = self.settings["systemEnabled"] != false;
        if !(PHONE && system) {
            self.play_for(Kind::Finished);
        }
        if system {
            self.posted.insert(
                TEST_TAG.to_string(),
                Posted {
                    target: String::new(),
                    request: None,
                },
            );
            self.alerts.show(
                Notification {
                    tag: TEST_TAG.to_string(),
                    title: "Test notification".to_string(),
                    body: "Notifications are working.".to_string(),
                    urgent: false,
                },
                cx,
            );
        }
    }

    // ---------- mute ----------

    pub fn muted(&self) -> bool {
        self.muted_until.is_some()
    }

    /// When the mute ends, as a clock time.
    pub fn muted_until(&self) -> Option<String> {
        self.muted_until
            .map(|until| until.format("%H:%M").to_string())
    }

    pub fn set_muted(&mut self, muted: bool, cx: &mut Context<Self>) {
        self.muted_until = muted.then(|| chrono::Local::now() + MUTE_DURATION);
        self.unmute = muted.then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(MUTE_DURATION).await;
                let _ = this.update(cx, |this, cx| this.set_muted(false, cx));
            })
        });
        self.report_presence(false, cx);
        cx.notify();
    }

    // ---------- presence ----------

    fn presence(&self, viewing: bool, cx: &App) -> Presence {
        let idle = cx
            .background_executor()
            .now()
            .saturating_duration_since(self.last_input);
        classify_presence(self.focused, idle, viewing)
    }

    /// The window gained or lost the focus.
    pub fn set_focused(&mut self, focused: bool, cx: &mut Context<Self>) {
        if focused && !self.focused {
            self.last_input = cx.background_executor().now();
        }
        self.focused = focused;
        self.report_presence(false, cx);
    }

    /// A key or pointer event in the window.
    pub fn input(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let was_idle = now.saturating_duration_since(self.last_input) >= PRESENCE_IDLE;
        self.last_input = now;
        if was_idle {
            self.report_presence(false, cx);
        }
    }

    fn report_presence(&mut self, force: bool, cx: &mut Context<Self>) {
        let current = (self.presence(false, cx) != Presence::Away, self.muted());
        let Some(report) = self.reporter.sync(current, force) else {
            return;
        };
        let workbench = self.workbench.clone();
        cx.spawn(async move |this, cx| {
            let params = AccessPresenceReportParams {
                active: report.0,
                muted: report.1,
            };
            if let Err(e) = workbench.request::<AccessPresenceReport>(&params).await {
                tracing::debug!("access.presence.report: {e}");
                let _ = this.update(cx, |this, _| this.reporter.failed(report));
            }
        })
        .detach();
    }
}

#[cfg(test)]
#[path = "tests/delivery.rs"]
pub(crate) mod tests;
