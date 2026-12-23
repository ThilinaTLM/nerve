use super::*;
use serde_json::json;

fn conversation(title: &str, status: &str, pending_work: bool) -> ConversationSummary {
    serde_json::from_value(json!({
        "id": title, "projectId": "proj_1", "title": title, "status": status,
        "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:00:00.000Z",
        "childCount": 0, "paused": false, "pendingWork": pending_work, "references": [],
        "pendingInput": null, "completedAt": null, "pinnedAt": null,
        "statusClearedAt": null, "lastUserMessageAt": null, "lastParentPromptAt": null,
        "parentConversationId": null, "parentToolCallId": null,
    }))
    .expect("summary")
}

fn launch(name: &str, status: &str) -> LaunchRecord {
    serde_json::from_value(json!({
        "id": name, "name": name, "projectId": "proj_1", "cwd": "/", "command": "c",
        "status": status, "startedAt": "2026-01-01T00:00:00.000Z",
    }))
    .expect("launch")
}

fn work() -> Work {
    let conversations = [
        conversation("running", "running", false),
        conversation("background", "idle", true),
        conversation("asking", "waiting", false),
        conversation("done", "idle", false),
    ];
    Work::collect(
        [("proj_1", "one", &conversations[..])],
        &[launch("web", "ready"), launch("old", "completed")],
    )
}

#[test]
fn lists_running_work_but_not_what_only_waits_for_the_user() {
    let work = work();
    let names = |items: &[Item]| items.iter().map(|i| i.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&work.conversations), ["running", "background"]);
    assert_eq!(names(&work.launches), ["web"]);
    assert_eq!(work.launches[0].project.as_deref(), Some("one"));
}

#[test]
fn asks_only_when_quitting_stops_the_daemon_and_something_may_run() {
    let running = Some(&DaemonState::Running);
    assert!(matches!(
        Stakes::of(running, true, true, work),
        Stakes::Running(_)
    ));
    assert_eq!(Stakes::of(None, true, true, work), Stakes::Nothing);
    assert_eq!(
        Stakes::of(running, true, true, Work::default),
        Stakes::Nothing
    );
    // Lost connection: not knowing is not "nothing".
    assert_eq!(
        Stakes::of(running, true, false, Work::default),
        Stakes::Unknown
    );
    assert_eq!(Stakes::of(running, false, false, work), Stakes::Nothing);
    let gone = DaemonState::Failed {
        reason: String::new(),
        crash_report: None,
    };
    assert_eq!(Stakes::of(Some(&gone), true, false, work), Stakes::Nothing);
}
