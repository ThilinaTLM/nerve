//! Which views an event re-renders, on a real Workspace without a daemon.

use std::collections::BTreeMap;

use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui::{AppContext as _, Entity, Focusable as _, TestAppContext, VisualTestContext};
use nerve_client::contracts::ConversationLiveNotice;
use nerve_client::{Client, ClientEvent, DaemonTarget};
use nerve_ui::components::ModalLayer;
use nerve_ui::{Theme, ThemeId};
use serde_json::json;

use super::Workspace;
use crate::hub::Hub;
use crate::panels::SearchPanel;

struct Harness<'a> {
    workspace: Entity<Workspace>,
    events: UnboundedSender<ClientEvent>,
    cx: &'a mut VisualTestContext,
}

impl<'a> Harness<'a> {
    fn open(cx: &'a mut TestAppContext) -> Self {
        let home = std::env::temp_dir().join("nerve-gpui-no-daemon");
        let (events, conversations) = unbounded();
        let (_, workbench) = unbounded();
        cx.update(|cx| cx.set_global(Theme::new(ThemeId::NerveDark)));
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            let hub = cx.new(|cx| {
                Hub::with_channels(
                    DaemonTarget::new(home),
                    None,
                    (Client::offline(), conversations),
                    (Client::offline(), workbench),
                    cx,
                )
            });
            Workspace::new(hub, window, cx)
        });
        // Past the startup screen, so the panels and the status bar are drawn.
        events
            .unbounded_send(ClientEvent::Connected {
                session_id: "session_1".into(),
            })
            .expect("the hub reads events");
        cx.run_until_parked();
        let renders = nerve_ui::perf::take_render_counts();
        assert!(
            renders.keys().any(|name| name.ends_with("::StatusBar")),
            "{renders:?}"
        );
        Self {
            workspace,
            events,
            cx,
        }
    }

    fn notice(&mut self, event_type: &str, data: serde_json::Value) -> BTreeMap<&'static str, u32> {
        self.event(ClientEvent::Notice {
            event_type: event_type.into(),
            data,
        })
    }

    /// Delivers an event and returns the renders per view it caused.
    fn event(&mut self, event: ClientEvent) -> BTreeMap<&'static str, u32> {
        self.events
            .unbounded_send(event)
            .expect("the hub reads events");
        self.settle()
    }

    /// Draws what is due and returns the renders per view.
    fn settle(&mut self) -> BTreeMap<&'static str, u32> {
        self.cx.run_until_parked();
        nerve_ui::perf::take_render_counts()
            .into_iter()
            .map(|(name, n)| (name.rsplit("::").next().unwrap_or(name), n))
            .collect()
    }
}

fn changed(title: &str) -> serde_json::Value {
    json!({"projectId": "proj_1", "summary": {
        "id": "conv_1", "projectId": "proj_1", "title": title, "status": "idle",
        "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:00:00.000Z",
        "childCount": 0, "paused": false, "pendingWork": false, "references": [],
        "pendingInput": null, "completedAt": null, "pinnedAt": null,
        "statusClearedAt": null, "lastUserMessageAt": null, "lastParentPromptAt": null,
        "parentConversationId": null, "parentToolCallId": null,
    }})
}

#[gpui::test]
fn only_a_changed_summary_renders(cx: &mut TestAppContext) {
    let mut harness = Harness::open(cx);
    // The panel shows the selected project only.
    harness.notice("conversation.changed", changed("Zero"));
    let renders = harness.notice("conversation.changed", changed("One"));
    assert!(!renders.contains_key("ConversationsPanel"), "{renders:?}");
    let hub = harness
        .workspace
        .read_with(harness.cx, |w, _| w.hub.clone());
    hub.update(harness.cx, |s, cx| s.select_project("proj_1".into(), cx));
    let renders = harness.settle();
    assert!(renders.contains_key("ConversationsPanel"), "{renders:?}");
    let renders = harness.notice("conversation.changed", changed("One"));
    assert!(renders.is_empty(), "{renders:?}");
    let renders = harness.notice("conversation.changed", changed("Two"));
    assert!(renders.contains_key("ConversationsPanel"), "{renders:?}");
}

#[gpui::test]
fn a_live_notice_for_a_closed_conversation_renders_nothing(cx: &mut TestAppContext) {
    let mut harness = Harness::open(cx);
    let notice = json!({"conversationId": "conv_closed", "delta": {
        "type": "assistant_text", "turnId": "turn_1", "contentIndex": 0, "delta": "Hi",
    }});
    serde_json::from_value::<ConversationLiveNotice>(notice.clone()).expect("a valid notice");
    let renders = harness.notice("conversation.live", notice);
    assert!(renders.is_empty(), "{renders:?}");
}

#[gpui::test]
fn only_a_connection_change_renders(cx: &mut TestAppContext) {
    let mut harness = Harness::open(cx);
    let renders = harness.event(ClientEvent::Connecting);
    assert!(renders.contains_key("StatusBar"), "{renders:?}");
    let renders = harness.event(ClientEvent::Connecting);
    assert!(renders.is_empty(), "{renders:?}");
}

/// The open conversation's own state (here a sub-agent's status) shows in the
/// composer, and in the transcript once it is loaded.
#[gpui::test]
fn a_sub_agent_change_renders_only_the_centre(cx: &mut TestAppContext) {
    let mut harness = Harness::open(cx);
    harness.notice("conversation.changed", changed("One"));
    let hub = harness
        .workspace
        .read_with(harness.cx, |w, _| w.hub.clone());
    hub.update(harness.cx, |s, cx| s.open_conversation("conv_1".into(), cx));
    harness.settle();
    let mut child = changed("Child");
    child["summary"]["id"] = json!("conv_2");
    child["summary"]["parentConversationId"] = json!("conv_1");
    let renders = harness.notice("conversation.changed", child.clone());
    assert!(renders.contains_key("Composer"), "{renders:?}");
    for view in ["ConversationsPanel", "StatusBar", "GitPanel", "Launchpad"] {
        assert!(!renders.contains_key(view), "{view}: {renders:?}");
    }
    let renders = harness.notice("conversation.changed", child);
    assert!(renders.is_empty(), "{renders:?}");
}

#[gpui::test]
fn a_keystroke_renders_only_the_editor(cx: &mut TestAppContext) {
    let mut harness = Harness::open(cx);
    let (hub, composer) = harness
        .workspace
        .read_with(harness.cx, |w, _| (w.hub.clone(), w.composer.clone()));
    hub.update(harness.cx, |s, cx| {
        s.select_project("proj_1".into(), cx);
        s.new_draft(None, cx);
    });
    harness.settle();
    harness.cx.update(|window, cx| {
        let focus = composer.focus_handle(cx);
        window.focus(&focus, cx);
    });
    // The first text marks the draft's tab, and the draw after a change of
    // the composer's other parts fills their caches.
    harness.cx.simulate_input("a");
    harness.settle();
    harness.cx.simulate_input("b");
    harness.settle();
    harness.cx.simulate_input("c");
    let renders = harness.settle();
    for view in renders.keys() {
        let expected = ["PromptEditor", "TextArea", "Composer", "Workspace"];
        assert!(expected.contains(view), "{view}: {renders:?}");
    }
    assert!(renders.contains_key("PromptEditor"), "{renders:?}");
}

/// Anything outside the panels that draws (a transcript, an animation, the
/// composer) redraws the window but not the panels.
#[gpui::test]
fn a_redraw_elsewhere_leaves_the_panels_alone(cx: &mut TestAppContext) {
    let mut harness = Harness::open(cx);
    let bell = harness
        .workspace
        .read_with(harness.cx, |w, _| w.notifications.clone());
    bell.update(harness.cx, |_, cx| cx.notify());
    let renders = harness.settle();
    assert_eq!(
        renders,
        BTreeMap::from([("Notifications", 1), ("TitleBar", 1), ("Workspace", 1)])
    );
}

/// The Settings tab is cached: what happens in conversations leaves it alone.
#[gpui::test]
fn an_open_settings_tab_ignores_conversation_changes(cx: &mut TestAppContext) {
    let mut harness = Harness::open(cx);
    let hub = harness
        .workspace
        .read_with(harness.cx, |w, _| w.hub.clone());
    hub.update(harness.cx, |s, cx| {
        s.select_project("proj_1".into(), cx);
        s.open_settings(crate::settings_target::SettingsTarget::page("general"), cx);
    });
    let renders = harness.settle();
    assert!(renders.contains_key("SettingsView"), "{renders:?}");
    let renders = harness.notice("conversation.changed", changed("One"));
    assert!(!renders.contains_key("SettingsView"), "{renders:?}");
    let renders = harness.notice("conversation.changed", changed("One"));
    assert!(renders.is_empty(), "{renders:?}");
}

/// What waits shows in the title bar without drawing the panels beside it.
#[gpui::test]
fn a_waiting_conversation_renders_the_island_and_not_the_panels(cx: &mut TestAppContext) {
    let mut harness = Harness::open(cx);
    let hub = harness
        .workspace
        .read_with(harness.cx, |w, _| w.hub.clone());
    hub.update(harness.cx, |s, cx| s.select_project("proj_1".into(), cx));
    harness.notice("conversation.changed", changed("One"));
    let mut waiting = changed("One");
    waiting["summary"]["status"] = json!("waiting");
    waiting["summary"]["pendingInput"] = json!({
        "kind": "user_input", "conversationId": "conv_1", "conversationTitle": "One",
        "toolCallId": "tool_1",
    });
    let renders = harness.notice("conversation.changed", waiting.clone());
    assert!(renders.contains_key("AttentionIsland"), "{renders:?}");
    // The launchpad's recent conversations show the state.
    assert!(renders.contains_key("Launchpad"), "{renders:?}");
    for view in ["GitPanel", "ReviewMarker"] {
        assert!(!renders.contains_key(view), "{view}: {renders:?}");
    }
    let renders = harness.notice("conversation.changed", waiting.clone());
    assert!(renders.is_empty(), "{renders:?}");
    // A change elsewhere leaves the marker alone.
    let mut other = changed("Other");
    other["summary"]["id"] = json!("conv_2");
    let renders = harness.notice("conversation.changed", other);
    assert!(!renders.contains_key("ReviewMarker"), "{renders:?}");
}

/// Opening goes through the workspace and the modal layer, which both reach
/// back into the dialog.
#[gpui::test]
fn a_review_dialog_opens_and_closes(cx: &mut TestAppContext) {
    let mut harness = Harness::open(cx);
    let hub = harness
        .workspace
        .read_with(harness.cx, |w, _| w.hub.clone());
    let target = serde_json::from_value(json!({"kind": "skill", "scope": "user", "id": "a"}))
        .expect("a valid target");
    hub.update(harness.cx, |s, cx| s.open_review(vec![target], 0, cx));
    let renders = harness.settle();
    assert!(renders.contains_key("ReviewDialog"), "{renders:?}");
    harness.cx.update(ModalLayer::close);
    let renders = harness.settle();
    assert!(!renders.contains_key("ReviewDialog"), "{renders:?}");
}

/// The Search panel follows its own model, not the project's conversations.
#[gpui::test]
fn a_conversation_change_does_not_render_the_search_panel(cx: &mut TestAppContext) {
    let mut harness = Harness::open(cx);
    let hub = harness
        .workspace
        .read_with(harness.cx, |w, _| w.hub.clone());
    hub.update(harness.cx, |s, cx| s.select_project("proj_1".into(), cx));
    harness
        .workspace
        .update(harness.cx, |w, cx| w.show_panel::<SearchPanel>(cx));
    let renders = harness.settle();
    assert!(renders.contains_key("SearchPanel"), "{renders:?}");
    let renders = harness.notice("conversation.changed", changed("One"));
    assert!(!renders.contains_key("SearchPanel"), "{renders:?}");
    let search = hub.read_with(harness.cx, |s, _| s.search.clone());
    search.update(harness.cx, |search, cx| {
        search.edit(|query| query.text = "a".into(), cx)
    });
    let renders = harness.settle();
    assert!(renders.contains_key("SearchPanel"), "{renders:?}");
}
