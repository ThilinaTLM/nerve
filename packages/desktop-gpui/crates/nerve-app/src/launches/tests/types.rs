use serde_json::json;

use super::*;

fn launch(id: &str) -> serde_json::Value {
    json!({
        "id": id, "cwd": "/w", "command": "pnpm dev", "status": "running",
        "startedAt": "2026-01-01T00:00:00.000Z", "projectId": "proj_1",
        "readiness": { "outcome": "pending" }, "somethingNew": [1, 2]
    })
}

#[test]
fn one_odd_run_does_not_hide_the_rest() {
    let result =
        json!({ "launches": [launch("launch_a"), { "id": "launch_b" }, launch("launch_c")] });
    let ids: Vec<String> = parse_launches(&result).into_iter().map(|l| l.id).collect();
    assert_eq!(ids, ["launch_a", "launch_c"]);
    assert!(parse_launches(&json!({})).is_empty());
}

#[test]
fn reads_the_optional_parts_of_a_run() {
    let mut value = launch("launch_a");
    value["definitionId"] = "launchdef_x".into();
    value["status"] = "failed".into();
    value["exitCode"] = 2.into();
    value["restartRootLaunchId"] = "launch_root".into();
    let run: LaunchRecord = serde_json::from_value(value).unwrap();
    assert_eq!(run.status, LaunchStatus::Failed);
    assert_eq!(run.definition_id.as_deref(), Some("launchdef_x"));
    assert_eq!(run.exit_code, Some(2));
    assert_eq!(run.restart_root_launch_id.as_deref(), Some("launch_root"));
}

#[test]
fn reads_a_catalog_and_skips_what_does_not_read() {
    let result = json!({ "catalog": {
        "projectId": "proj_1", "revision": "r7",
        "folders": [
            { "id": "launchfolder_a", "label": "Apps", "parentFolderId": null, "order": 0 },
            { "id": 5 }
        ],
        "definitions": [{
            "id": "launchdef_a", "scope": { "kind": "project", "projectId": "proj_1" },
            "parentFolderId": "launchfolder_a", "order": 0, "command": "pnpm dev",
            "port": 3000, "runPolicy": "concurrent", "createdAt": "x", "updatedAt": "y"
        }, { "nope": true }]
    }});
    let catalog = parse_catalog(&result).unwrap();
    assert_eq!(catalog.revision, "r7");
    assert_eq!(catalog.folders.len(), 1);
    let definition = &catalog.definitions[0];
    assert_eq!(definition.run_policy, RunPolicy::Concurrent);
    assert_eq!(definition.port, Some(3000));
    assert_eq!(
        definition.parent_folder_id.as_deref(),
        Some("launchfolder_a")
    );
    assert!(parse_catalog(&json!({ "catalog": {} })).is_err());
}

#[test]
fn only_a_broken_launch_file_blocks_launches() {
    let health = json!({ "projectId": "proj_1", "issues": [
        { "projectId": "proj_1", "type": "launch-definitions", "label": "Launches",
          "resetDescription": "", "path": "/p/.nerve/launches.json",
          "classification": "migrated", "message": "m", "resetOffered": false },
        { "projectId": "proj_1", "type": "launch-definitions", "label": "Launches",
          "resetDescription": "", "path": "/p/.nerve/launches.json",
          "classification": "incompatible", "message": "m", "resetOffered": false },
        { "projectId": "proj_1", "type": "settings", "label": "Settings",
          "resetDescription": "", "path": "/p/.nerve/settings.json",
          "classification": "corrupted", "message": "m", "resetOffered": true }
    ]});
    let (project, issues) = parse_health(&health).unwrap();
    assert_eq!(project, "proj_1");
    let blocking: Vec<bool> = issues.iter().map(ConfigIssue::blocks_launches).collect();
    assert_eq!(blocking, [false, true, false]);
    assert!(
        issues[1]
            .display_message()
            .starts_with("Written by a newer Nerve")
    );
    assert_eq!(issues[2].display_message(), "m");
}

#[test]
fn a_port_listener_is_sent_back_as_the_daemon_described_it() {
    let value = json!({
        "protocol": "tcp6", "address": "::", "port": 3000, "pid": 42, "identity": "linux:1"
    });
    let listener: PortListener = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(serde_json::to_value(&listener).unwrap(), value);
}
