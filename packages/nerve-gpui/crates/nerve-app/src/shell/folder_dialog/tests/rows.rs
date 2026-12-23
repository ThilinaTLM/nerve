use serde_json::json;

use super::*;

fn project(id: &str, directory: &str) -> Project {
    serde_json::from_value(json!({
        "id": id, "name": id, "directory": directory,
        "createdAt": "2026-01-01T00:00:00.000Z", "updatedAt": "2026-01-01T00:00:00.000Z",
    }))
    .expect("a project")
}

fn rows(projects: &[Project]) -> Vec<FolderRow> {
    let entry = |name: &str, signals: &[&str]| {
        json!({
            "name": name, "path": format!("/home/me/{name}"), "kind": "directory",
            "hidden": false, "signals": signals,
        })
    };
    let listing = serde_json::from_value(json!({
        "path": "/home/me", "parent": "/home", "signals": [],
        "entries": [
            entry("homework", &[]),
            entry("tool", &["git", "package", "workspace", "rust"]),
            entry("work", &[]),
        ],
    }))
    .expect("a listing");
    folder_rows(&listing, projects)
}

#[test]
fn folders_show_what_is_known_about_them() {
    let rows = rows(&[
        project("tool", "/home/me/tool/"),
        project("a", "/home/me/work/a"),
        project("a_again", "/home/me/work/a"),
        project("b", "/home/me/work/deep/b"),
        project("other", "/srv/work"),
    ]);
    let known: Vec<_> = rows
        .iter()
        .map(|row| (row.git, row.project.as_deref(), row.detail.as_ref()))
        .collect();
    assert_eq!(
        known,
        [
            (false, None, ""),
            (true, Some("tool"), "Node, Rust"),
            (false, None, "2 projects"),
        ]
    );
}

#[test]
fn names_that_start_with_the_text_come_first() {
    assert_eq!(matching(&rows(&[]), "WORK"), [2, 0]);
    assert_eq!(matching(&rows(&[]), ""), [0, 1, 2]);
}

#[test]
fn folders_that_hold_projects_are_places() {
    let found = serde_json::from_value(json!({
        "platform": "linux", "separator": "/", "home": "/home/me", "caseInsensitive": false,
        "places": [
            {"id": "home", "label": "Home", "path": "/home/me"},
            {"id": "projects", "label": "Projects", "path": "/home/me/Projects"},
        ],
        "locations": [{"kind": "root", "label": "Computer", "path": "/"}],
    }))
    .expect("locations");
    let projects = [
        project("a", "/home/me/Projects/a"),
        project("b", "/srv/one"),
        project("c", "/data/work/c"),
        project("d", "/data/work/d"),
        project("e", "/mnt/work/e"),
    ];
    let labels: Vec<_> = places(Some(&found), &projects)
        .into_iter()
        .map(|place| (place.label.to_string(), place.projects))
        .collect();
    let expected = [
        ("Home", false),
        ("Projects", false),
        ("/data/work", true),
        ("/mnt/work", true),
        ("srv", true),
        ("Computer", false),
    ];
    assert_eq!(
        labels,
        expected.map(|(label, projects)| (label.to_string(), projects))
    );
}
