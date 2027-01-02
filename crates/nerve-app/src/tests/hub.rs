use futures::channel::mpsc::unbounded;
use gpui::TestAppContext;

use super::*;

#[gpui::test]
fn a_tab_loads_when_it_is_first_shown(cx: &mut TestAppContext) {
    let home = std::env::temp_dir().join("nerve-gpui-no-daemon");
    let hub = cx.new(|cx| {
        let (_, conversations) = unbounded();
        let (_, workbench) = unbounded();
        Hub::with_channels(
            DaemonTarget::new(home),
            None,
            (Client::offline(), conversations),
            (Client::offline(), workbench),
            cx,
        )
    });
    let requested = |cx: &mut TestAppContext, id: &str| {
        hub.read_with(cx, |hub, cx| {
            let conversation = hub.conversation(id, cx).expect("an open tab is tracked");
            conversation.read(cx).is_requested()
        })
    };
    hub.update(cx, |hub, cx| {
        hub.index.update(cx, |index, cx| index.select("proj_1", cx));
        hub.update_tabs(cx, |tabs| {
            tabs.select_project("proj_1");
            tabs.open_conversation("conv_a");
            tabs.open_conversation("conv_b");
        });
        hub.show_session(cx);
    });
    cx.run_until_parked();
    assert!(requested(cx, "conv_b"));
    assert!(!requested(cx, "conv_a"));

    hub.update(cx, |hub, cx| {
        hub.activate_tab(&TabKey::Conversation("conv_a".into()), cx)
    });
    cx.run_until_parked();
    assert!(requested(cx, "conv_a"));
}

fn summary(id: &str, parent: Option<&str>, status: &str) -> serde_json::Value {
    serde_json::json!({
        "id": id, "projectId": "proj_1", "title": id, "status": status,
        "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:00:00.000Z",
        "childCount": 0, "paused": false, "pendingWork": false, "references": [],
        "pendingInput": null, "completedAt": null, "pinnedAt": null,
        "statusClearedAt": null, "lastUserMessageAt": null, "lastParentPromptAt": null,
        "parentConversationId": parent, "parentToolCallId": null,
    })
}

/// A sub-agent on screen in its lead's tab, both loaded.
fn hub_showing_a_sub_agent(cx: &mut TestAppContext) -> Entity<Hub> {
    let home = std::env::temp_dir().join("nerve-gpui-no-daemon");
    let hub = cx.new(|cx| {
        let (_, conversations) = unbounded();
        let (_, workbench) = unbounded();
        Hub::with_channels(
            DaemonTarget::new(home),
            None,
            (Client::offline(), conversations),
            (Client::offline(), workbench),
            cx,
        )
    });
    hub.update(cx, |hub, cx| {
        for id in ["lead", "child"] {
            let conversation =
                cx.new(|cx| Conversation::with_transcript(id.into(), Default::default(), cx));
            hub.conversations.push(conversation);
        }
        hub.update_tabs(cx, |tabs| {
            tabs.select_project("proj_1");
            tabs.open_conversation("lead");
        });
        hub.open
            .update(cx, |open, cx| open.show_agent("lead", "child", cx));
    });
    hub
}

fn child_runs(hub: &Entity<Hub>, cx: &mut TestAppContext) -> bool {
    hub.read_with(cx, |hub, cx| {
        let child = hub.conversation("child", cx).expect("open");
        child.read(cx).transcript.read(cx).transcript().running()
    })
}

#[gpui::test]
fn a_sub_agent_on_screen_follows_its_own_status(cx: &mut TestAppContext) {
    let hub = hub_showing_a_sub_agent(cx);
    let changed = |cx: &mut TestAppContext, status: &str| {
        let notice = serde_json::json!({
            "projectId": "proj_1",
            "summary": summary("child", Some("lead"), status),
        });
        hub.update(cx, |hub, cx| {
            hub.handle_notice(ConversationChangedNotice::TYPE, notice, cx)
        });
    };
    changed(cx, "running");
    assert!(child_runs(&hub, cx));
    hub.read_with(cx, |hub, cx| {
        assert!(hub.is_busy(cx), "Stop is offered");
        assert!(hub.rewind_locked("child", cx));
        assert!(hub.is_sub_agent("child", cx) && !hub.is_sub_agent("lead", cx));
    });

    changed(cx, "idle");
    assert!(!child_runs(&hub, cx));
    hub.read_with(cx, |hub, cx| assert!(!hub.is_busy(cx)));
}

/// As when a notification opens the sub-agent together with its lead.
#[gpui::test]
fn a_sub_agent_loaded_before_its_lead_learns_that_it_runs(cx: &mut TestAppContext) {
    let hub = hub_showing_a_sub_agent(cx);
    hub.update(cx, |hub, cx| {
        let lead = hub.conversation("lead", cx).expect("open");
        lead.update(cx, |lead, _| {
            let child = summary("child", Some("lead"), "running");
            lead.children = vec![serde_json::from_value(child).expect("summary")];
        });
        hub.sync_children(&lead, cx);
    });
    assert!(child_runs(&hub, cx));
}
