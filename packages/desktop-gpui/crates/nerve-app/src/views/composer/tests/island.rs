use nerve_client::contracts::{AsyncBash, AsyncBashStatus};

use super::*;

#[test]
fn fold_hides_only_a_settled_tail_of_more_than_one() {
    let items: Vec<bool> = (0..7).map(|_| false).collect();
    // Seven rows: six visible plus one is never folded alone.
    assert_eq!(fold(&items, |p| *p).1.len(), 0);
    let items: Vec<bool> = (0..9).map(|_| false).collect();
    let (rows, folded) = fold(&items, |p| *p);
    assert_eq!((rows.len(), folded.len()), (6, 3));
    // A pinned (live) row past the budget stays visible.
    let mut items: Vec<bool> = (0..12).map(|_| false).collect();
    items[8] = true;
    let (rows, folded) = fold(&items, |p| *p);
    assert_eq!((rows.len(), folded.len()), (9, 3));
}

fn bash(id: &str, status: AsyncBashStatus, started: &str, finished: Option<&str>) -> AsyncBash {
    serde_json::from_value(serde_json::json!({
        "id": id,
        "command": format!("echo {id}"),
        "conversationId": "conv",
        "startedAt": started,
        "finishedAt": finished,
        "exitCode": finished.map(|_| 0),
        "processRef": null,
        "status": status,
        "toolCallId": "tool",
        "workingDirectory": "/tmp",
    }))
    .expect("async bash")
}

#[test]
fn commands_list_running_first_then_five_latest_settled() {
    let mut commands = vec![bash(
        "run",
        AsyncBashStatus::Running,
        "2026-01-01T00:00:00Z",
        None,
    )];
    for i in 0..7 {
        commands.push(bash(
            &format!("done{i}"),
            AsyncBashStatus::Completed,
            "2026-01-01T00:00:00Z",
            Some(&format!("2026-01-01T00:00:0{i}Z")),
        ));
    }
    let ids: Vec<_> = command_entries(&commands)
        .into_iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(ids, ["run", "done6", "done5", "done4", "done3", "done2"]);
}

#[test]
fn background_commands_and_sub_agent_work_are_stoppable() {
    use crate::conversation::has_stoppable_work;
    let running = bash(
        "run",
        AsyncBashStatus::Running,
        "2026-01-01T00:00:00Z",
        None,
    );
    let done = bash(
        "done",
        AsyncBashStatus::Completed,
        "2026-01-01T00:00:00Z",
        Some("2026-01-01T00:00:01Z"),
    );
    assert!(!has_stoppable_work(&[], &[]));
    assert!(!has_stoppable_work(std::slice::from_ref(&done), &[]));
    assert!(has_stoppable_work(&[running], &[]));
}
