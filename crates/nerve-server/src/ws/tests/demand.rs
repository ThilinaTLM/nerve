use serde_json::json;

use super::*;

fn request(method: &str, params: Value) -> String {
    json!({ "kind": "request", "data": { "method": method, "params": params } }).to_string()
}

#[test]
fn project_notices_follow_the_connections_demand() {
    let demand = Demand::default();
    let project = json!({ "projectId": "p" });
    let repo = json!({ "projectId": "p", "repo": "." });
    let heard = |demand: &Demand| {
        [
            demand.accepts("filesystem.project.changed", &project),
            demand.accepts("git.workspace.changed", &project),
            demand.accepts("github.pr.changed", &repo),
            demand.accepts("github.issue.changed", &repo),
        ]
    };
    assert_eq!(heard(&demand), [false; 4]);
    demand.receive(&request("filesystem.project.monitor.sync", project.clone()));
    let visible = json!({ "projectId": "p", "visible": true });
    demand.receive(&request("git.workspace.watch.sync", visible));
    demand.receive(&request("github.pr.watch.sync", repo.clone()));
    demand.receive(&request("github.issue.watch.sync", repo.clone()));
    assert_eq!(heard(&demand), [true; 4]);
    demand.receive(&request(
        "filesystem.project.monitor.clear",
        project.clone(),
    ));
    let released = json!({ "projectId": "p", "visible": false, "detail": [] });
    demand.receive(&request("git.workspace.watch.sync", released));
    demand.receive(&request("github.pr.watch.clear", repo.clone()));
    demand.receive(&request("github.issue.watch.clear", repo.clone()));
    assert_eq!(heard(&demand), [false; 4]);
    assert!(demand.accepts("settings.updated", &json!({})));
    assert!(!demand.accepts("git.repository.changed", &project));
}
