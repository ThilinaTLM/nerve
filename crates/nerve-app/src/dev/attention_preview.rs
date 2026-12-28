//! `NERVE_GPUI_ATTENTION_PREVIEW=<scenario>`: the real workspace without a
//! daemon, fed scripted events, so every notification entry and island view
//! can be seen (dev only). Scenarios: `popover`, `health`, `many`, `island`,
//! `work-one`, `work-many`, `arrival`, `work-arrival`, `bell-needs`,
//! `bell-system`, `bell-failure`, `bell-running`, `dialog-error`.

use std::time::Duration;

use anyhow::Result;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui::prelude::*;
use gpui::{
    App, AsyncApp, Bounds, Entity, TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions,
    px, size,
};
use gpui_platform::application;
use nerve_client::{Client, ClientEvent, DaemonTarget};
use nerve_ui::{Assets, Theme, ThemeId};
use serde_json::{Value, json};

use crate::attention::health::SettingsNotice;
use crate::hub::Hub;
use crate::local_storage::LocalStorage;
use crate::shell::workspace::Workspace;

const LONG: &str = "Rework the storage migration so that interrupted upgrades resume without losing a single attachment or branch";

struct Feed {
    hub: Entity<Hub>,
    conversations: UnboundedSender<ClientEvent>,
    workbench: UnboundedSender<ClientEvent>,
}

impl Feed {
    fn workbench(&self, event_type: &str, data: Value) {
        let _ = self.workbench.unbounded_send(ClientEvent::Notice {
            event_type: event_type.into(),
            data,
        });
    }

    fn activity(&self, activity: Value) {
        self.workbench("activity.updated", json!({ "activity": activity }));
    }

    fn conversation(&self, project: &str, id: &str, title: &str, extra: Value) {
        let mut summary = json!({
            "id": id, "projectId": project, "title": title, "status": "idle",
            "createdAt": ago(90), "updatedAt": ago(3), "childCount": 0, "paused": false,
            "pendingWork": false, "references": [], "pendingInput": null,
            "completedAt": null, "pinnedAt": null, "statusClearedAt": null,
            "lastUserMessageAt": null, "lastParentPromptAt": null,
            "parentConversationId": null, "parentToolCallId": null,
        });
        for (key, value) in extra.as_object().into_iter().flatten() {
            summary[key] = value.clone();
        }
        let _ = self.conversations.unbounded_send(ClientEvent::Notice {
            event_type: "conversation.changed".into(),
            data: json!({ "projectId": project, "summary": summary }),
        });
    }

    fn waiting(&self, project: &str, id: &str, title: &str, kind: &str) {
        self.conversation(
            project,
            id,
            title,
            json!({"status": "waiting", "pendingInput": {
                "kind": kind, "conversationId": id, "conversationTitle": title,
                "toolCallId": "tool_1",
            }}),
        );
    }

    fn waiting_set(&self) {
        self.waiting("proj_1", "conv_a", "Fix the login redirect", "approval");
        self.waiting("proj_2", "conv_q", LONG, "user_input");
        self.waiting("proj_1", "conv_p", "Plan the 2.0 release", "plan_review");
    }

    fn running_work(&self, count: usize) {
        self.activity(activity(
            "act_copy",
            "files.copy",
            "Copying 12 items",
            "running",
            json!({"phase": "assets/textures/very-long-file-name-that-keeps-going-on.png",
                "progress": {"completed": 3, "total": 12}, "actions": {"cancel": true, "retry": false}}),
        ));
        if count > 1 {
            self.activity(activity(
                "act_prune",
                "maintenance.prune",
                "Pruning old conversations",
                "running",
                json!({"message": "Removing attachments", "progress": {"completed": 40, "total": 80}}),
            ));
            self.activity(activity(
                "act_move",
                "files.move",
                "Moving docs",
                "running",
                json!({}),
            ));
        }
    }

    /// Daemon activities of every kind of entry.
    fn entries(&self) {
        self.activity(activity(
            "act_index",
            "packs.download",
            "Downloading the voice model",
            "running",
            json!({"progress": {"completed": 45, "total": 100}, "actions": {"cancel": true, "retry": false}}),
        ));
        self.activity(activity(
            "act_pull",
            "git.pull",
            "Updating 3 repositories",
            "running",
            json!({"scope": {"projectId": "proj_2", "projectName": "aegira"}}),
        ));
        for (id, title, status) in [
            ("step_1", "aegira/api", "succeeded"),
            ("step_2", "aegira/web", "running"),
            ("step_3", "aegira/docs", "queued"),
            ("step_4", "aegira/infra", "failed"),
        ] {
            self.activity(activity(
                id,
                "git.pull",
                title,
                status,
                json!({"parentId": "act_pull"}),
            ));
        }
        self.activity(activity(
            "act_push",
            "git.push",
            "Push failed",
            "failed",
            json!({"error": {"message": "The remote rejected the branch because it is behind. Pull the latest changes, resolve any conflicts, then push again; nothing on the remote was changed."},
                "scope": {"projectId": "proj_2", "projectName": "aegira", "repositoryPath": "services/api"},
                "actions": {"cancel": false, "retry": true}}),
        ));
        self.activity(activity(
            "act_cancel",
            "files.copy",
            "Copied 4 of 9 items",
            "cancelled",
            json!({}),
        ));
        self.activity(activity(
            "act_done",
            "git.fetch",
            "Fetched origin",
            "succeeded",
            json!({}),
        ));
        self.activity(activity(
            "act_jobs",
            "background-job.cleanup",
            "Cleanup job is failing",
            "failed",
            json!({"notice": true, "settingsPage": "background-jobs", "error": {"message": "Disk is full"}}),
        ));
        self.activity(activity(
            "act_unreadable",
            "conversations.unreadable",
            "3 conversations can't be read",
            "failed",
            json!({"notice": true, "unreadableConversations": [
                {"id": "conv_x", "title": "Old spike", "projectId": "proj_1", "projectName": "PPlied", "error": "Unsupported record version"},
                {"id": "conv_y", "title": LONG, "projectId": "proj_1", "projectName": "PPlied", "error": "Unsupported record version"},
                {"id": "conv_z", "title": "", "projectId": "proj_2", "projectName": "aegira", "error": "Unsupported record version"},
            ]}),
        ));
    }

    fn health(&self, cx: &mut AsyncApp) {
        let notice = SettingsNotice {
            health: serde_json::from_value(json!({"invalid": [
                {"id": "permissions", "path": "/home/me/.nerve/config/permissions.json", "reason": "Unexpected token at line 4"},
                {"id": "ui", "path": "/home/me/.nerve/config/ui.json", "reason": "\"theme\" must be a string"},
            ]}))
            .ok(),
            pending: false,
            error: Some("Settings health request failed (503)".into()),
        };
        cx.update(|cx| {
            let inbox = self.hub.read(cx).inbox.clone();
            inbox.update(cx, |inbox, cx| inbox.show_settings(notice, cx));
        });
        let issue = |kind: &str, label: &str, classification: &str| {
            json!({"projectId": "proj_1", "type": kind, "label": label,
                "resetDescription": "Saved launches are removed.",
                "path": format!("/home/me/PPlied/.nerve/{kind}.json"),
                "files": ["/home/me/PPlied/.nerve/old.json"],
                "classification": classification,
                "message": "Expected a list of launches", "resetOffered": true})
        };
        self.workbench(
            "project.configuration.health",
            json!({"projectId": "proj_1", "issues": [
                issue("launch-definitions", "Launch definitions", "corrupted"),
                issue("scratch-notes", "Scratch notes", "incompatible"),
                issue("legacy-files", "Old project settings", "legacy"),
                issue("pinned-commands", "Pinned commands", "migrated"),
            ]}),
        );
    }

    fn open_popover(&self, cx: &mut AsyncApp) {
        cx.update(|cx| {
            let inbox = self.hub.read(cx).inbox.clone();
            inbox.update(cx, |inbox, cx| inbox.set_open(true, cx));
        });
    }

    fn expand(&self, cx: &mut AsyncApp) {
        cx.update(|cx| {
            let island = self.hub.read(cx).island.clone();
            island.update(cx, |island, cx| island.expand(cx));
        });
    }
}

fn ago(minutes: i64) -> String {
    (chrono::Utc::now() - chrono::Duration::minutes(minutes)).to_rfc3339()
}

fn activity(id: &str, kind: &str, title: &str, status: &str, extra: Value) -> Value {
    let running = matches!(status, "running" | "queued");
    let mut activity = json!({
        "id": id, "revision": if running { 1 } else { 2 }, "kind": kind, "title": title,
        "status": status, "startedAt": ago(2), "updatedAt": ago(1),
        "actions": {"cancel": false, "retry": false},
    });
    if !running {
        activity["finishedAt"] = json!(ago(1));
    }
    for (key, value) in extra.as_object().into_iter().flatten() {
        activity[key] = value.clone();
    }
    activity
}

async fn script(scenario: String, feed: Feed, cx: &mut AsyncApp) {
    let pause = |cx: &AsyncApp, ms| cx.background_executor().timer(Duration::from_millis(ms));
    let _ = feed.conversations.unbounded_send(ClientEvent::Connected {
        session_id: "preview".into(),
    });
    cx.update(|cx| {
        let index = feed.hub.read(cx).index.clone();
        index.update(cx, |index, cx| {
            for (id, name) in [("proj_1", "PPlied"), ("proj_2", "aegira")] {
                let project = serde_json::from_value(json!({
                    "id": id, "name": name, "directory": format!("/home/me/{name}"),
                    "createdAt": ago(900), "updatedAt": ago(900),
                }))
                .expect("a valid project");
                index.insert_project(project, cx);
                index
                    .list_or_insert(id, cx)
                    .update(cx, |list, cx| list.set(Vec::new(), cx));
            }
        });
        feed.hub
            .update(cx, |hub, cx| hub.select_project("proj_1".into(), cx));
    });
    // The first read of the work and the conversations is quiet.
    feed.activity(activity(
        "act_first",
        "git.fetch",
        "Fetched",
        "succeeded",
        json!({}),
    ));
    feed.conversation("proj_1", "conv_idle", "Idle", json!({}));
    pause(cx, 300).await;
    match scenario.as_str() {
        "popover" => {
            feed.waiting_set();
            feed.waiting(
                "proj_1",
                "conv_c",
                "Deploy the preview",
                "configuration_blocked",
            );
            feed.conversation(
                "proj_1",
                "conv_f",
                "Migrate the API",
                json!({"status": "failed"}),
            );
            feed.conversation(
                "proj_2",
                "conv_i",
                "Tidy the docs",
                json!({"status": "interrupted"}),
            );
            feed.conversation(
                "proj_1",
                "conv_done",
                "Write release notes",
                json!({"status": "running"}),
            );
            pause(cx, 100).await;
            feed.conversation(
                "proj_1",
                "conv_done",
                "Write release notes",
                json!({"completedAt": ago(0)}),
            );
            feed.entries();
            pause(cx, 300).await;
            feed.open_popover(cx);
        }
        "health" => {
            feed.health(cx);
            pause(cx, 300).await;
            feed.open_popover(cx);
        }
        "many" => {
            for n in 0..14 {
                feed.waiting(
                    "proj_1",
                    &format!("conv_{n}"),
                    &format!("{n}. {LONG}"),
                    "approval",
                );
            }
            feed.running_work(3);
            pause(cx, 900).await;
            feed.expand(cx);
        }
        "island" => {
            feed.waiting_set();
            feed.running_work(3);
            pause(cx, 900).await;
            feed.activity(activity(
                "act_prune",
                "maintenance.prune",
                "Pruned old conversations",
                "succeeded",
                json!({"message": "Removed 80 conversations"}),
            ));
            feed.activity(activity(
                "act_move",
                "files.move",
                "Could not move docs",
                "failed",
                json!({"error": {"message": "Permission denied: docs/archive"}}),
            ));
            pause(cx, 300).await;
            feed.expand(cx);
        }
        "work-one" => feed.running_work(1),
        "work-many" => {
            feed.running_work(3);
            // Past the arrival lines.
            pause(cx, 14_000).await;
        }
        "arrival" => feed.waiting("proj_2", "conv_q", LONG, "user_input"),
        "work-arrival" => feed.running_work(1),
        "bell-needs" => {
            feed.waiting_set();
            pause(cx, 300).await;
            cx.update(|cx| {
                let island = feed.hub.read(cx).island.clone();
                island.update(cx, |island, cx| island.later(cx));
            });
        }
        "bell-system" => feed.health(cx),
        "bell-failure" => feed.activity(activity(
            "act_push",
            "git.push",
            "Push failed",
            "failed",
            json!({}),
        )),
        "bell-running" => feed.activity(activity(
            "act_dl",
            "packs.download",
            "Downloading the voice model",
            "running",
            json!({}),
        )),
        "dialog-error" => {
            let target = serde_json::from_value(
                json!({"kind": "skill", "scope": "user", "id": "deploy-helper"}),
            )
            .expect("a valid target");
            cx.update(|cx| {
                feed.hub
                    .update(cx, |hub, cx| hub.open_review(vec![target], 0, cx))
            });
        }
        other => tracing::error!("unknown attention preview scenario {other:?}"),
    }
}

pub fn run(scenario: String, theme: ThemeId, window_size: (f32, f32)) -> Result<()> {
    application().with_assets(Assets).run(move |cx: &mut App| {
        if let Err(e) = nerve_ui::load_fonts(cx) {
            tracing::error!("loading fonts: {e:#}");
        }
        super::apply_motion_override(cx);
        let home = std::env::temp_dir().join("nerve-gpui-attention-preview");
        let _ = std::fs::create_dir_all(&home);
        LocalStorage::init(&home, cx);
        cx.set_global(Theme::new(theme));
        nerve_ui::text_area::bind_keys(cx);
        nerve_ui::prelude::bind_modal_keys(cx);
        crate::actions::bind_keys(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(window_size.0), px(window_size.1)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Nerve".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                window_decorations: Some(WindowDecorations::Client),
                ..Default::default()
            },
            move |window, cx| {
                let (conversations, conversation_events) = unbounded();
                let (workbench, workbench_events) = unbounded();
                let hub = cx.new(|cx| {
                    Hub::with_channels(
                        DaemonTarget::new(home.clone()),
                        None,
                        (Client::offline(), conversation_events),
                        (Client::offline(), workbench_events),
                        cx,
                    )
                });
                let feed = Feed {
                    hub: hub.clone(),
                    conversations,
                    workbench,
                };
                let scenario = scenario.clone();
                cx.spawn(async move |cx| script(scenario, feed, cx).await)
                    .detach();
                cx.new(|cx| Workspace::new(hub, window, cx))
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}
