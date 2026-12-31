use super::*;

fn project(id: &str, dir: &str, updated: &str) -> Project {
    serde_json::from_value(serde_json::json!({
        "id": id, "name": folder_name(dir), "directory": dir,
        "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": updated,
    }))
    .unwrap()
}

fn conversation(project: &str, status: &str, prompt: &str) -> ConversationSummary {
    serde_json::from_value(serde_json::json!({
        "id": format!("conv_{project}_{status}"), "projectId": project, "title": "T",
        "status": status, "createdAt": "2026-01-01T00:00:00.000Z",
        "updatedAt": prompt, "lastUserMessageAt": prompt, "childCount": 0,
        "paused": false, "pendingWork": false, "references": [], "pendingInput": null,
        "completedAt": null, "pinnedAt": null, "statusClearedAt": null,
        "parentConversationId": null, "parentToolCallId": null,
    }))
    .unwrap()
}

fn labels(items: &[ProjectItem]) -> Vec<&str> {
    items.iter().map(|i| i.label.as_str()).collect()
}

#[test]
fn labels_shorten_paths_and_disambiguate_folders() {
    let home = Some("/home/me");
    assert_eq!(tilde_path("/home/me/Projects/api/", home), "~/Projects/api");
    assert_eq!(short_label("/home/me/Projects/api", home), "~/P/api");
    let projects = [
        project("a", "/home/me/work/api", "2026-01-01T00:00:00.000Z"),
        project("b", "/home/me/play/api", "2026-01-01T00:00:00.000Z"),
        project("c", "/home/me/web", "2026-01-01T00:00:00.000Z"),
    ];
    let items = build_items(&projects, |_| &[], home, &HashMap::new());
    let mut l = labels(&items);
    l.sort();
    assert_eq!(l, ["web", "~/p/api", "~/w/api"]);
}

#[test]
fn orders_by_visit_then_activity_and_quick_tabs_are_alphabetical() {
    let projects = [
        project("a", "/p/alpha", "2026-01-01T00:00:00.000Z"),
        project("b", "/p/beta", "2026-01-02T00:00:00.000Z"),
        project("c", "/p/gamma", "2026-01-03T00:00:00.000Z"),
        project("d", "/p/delta", "2026-01-01T00:00:00.000Z"),
    ];
    let mut conversations = HashMap::new();
    conversations.insert(
        "a".to_string(),
        vec![conversation("a", "idle", "2026-02-01T00:00:00.000Z")],
    );
    conversations.insert(
        "d".to_string(),
        vec![conversation("d", "failed", "2025-01-01T00:00:00.000Z")],
    );
    let recency = HashMap::from([("/p/beta".to_string(), 5)]);
    let items = build_items(
        &projects,
        |id| conversations.get(id).map_or(&[], Vec::as_slice),
        None,
        &recency,
    );
    // Visited first, then by latest prompt or update.
    assert_eq!(labels(&items), ["beta", "alpha", "gamma", "delta"]);

    // Two recent, the active one replaces the last, the failed one is promoted.
    let quick = quick_items(&items, Some("/p/gamma"), 2);
    assert_eq!(labels(&quick), ["beta", "delta", "gamma"]);
}

#[test]
fn a_place_is_the_folder_around_the_project() {
    let home = Some("/home/me");
    assert_eq!(place_label("/home/me/Projects/api", home), "~/Projects");
    assert_eq!(place_label("/home/me/api", home), "~");
    assert_eq!(place_label("/api", home), "/");
    assert_eq!(place_label("/srv/www/site", home), "/srv/www");
    assert_eq!(place_label(r"D:\api", None), r"D:\");
}

#[test]
fn a_long_place_loses_whole_folders_from_its_middle() {
    let home = Some("/home/me");
    assert_eq!(
        place_label("/home/me/work/clients/acme/platform/services/api", home),
        "~/work/…/platform/services"
    );
    assert_eq!(
        place_label("/var/lib/containers/storage/volumes/data/api", home),
        "/var/…/storage/volumes/data"
    );
    assert_eq!(
        place_label(
            r"C:\Users\me\work\clients\acme\platform\api",
            Some(r"C:\Users\me")
        ),
        r"~\work\clients\acme\platform"
    );
    // Nothing to drop between the first folder and the last.
    let long = "/a-folder-with-a-really-long-name-in-it/api";
    assert_eq!(
        place_label(long, home),
        "/a-folder-with-a-really-long-name-in-it"
    );
}

#[test]
fn windows_paths_shorten_like_unix_ones() {
    let home = Some(r"C:\Users\me");
    let directory = r"C:\Users\me\Projects\api";
    assert_eq!(tilde_path(directory, home), r"~\Projects\api");
    assert_eq!(short_label(directory, home), r"~\P\api");
    assert_eq!(short_label(r"D:\work\api", home), r"D:\w\api");
    assert_eq!(tilde_path(r"C:\Users\meg", home), r"C:\Users\meg");
}
