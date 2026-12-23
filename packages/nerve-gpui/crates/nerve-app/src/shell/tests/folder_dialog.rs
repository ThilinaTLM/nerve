use serde_json::json;

use super::*;

fn ids(query: &str) -> Vec<String> {
    let listing = serde_json::from_value(json!({
        "path": "/home/me",
        "parent": "/home",
        "signals": [],
        "entries": [{
            "name": "work", "path": "/home/me/work", "kind": "directory",
            "hidden": false, "signals": ["git"],
        }],
    }))
    .unwrap();
    let places = [
        ("Home".into(), "/home/me".to_string()),
        ("Root".into(), "/".to_string()),
    ];
    sections(Some(&listing), &places, query)
        .into_iter()
        .flat_map(|section| section.items)
        .map(|item| item.id.to_string())
        .collect()
}

#[test]
fn rows_follow_the_typed_text() {
    // The parent, the folders, then the other places.
    assert_eq!(ids(""), ["go:/home", "go:/home/me/work", "go:/"]);
    // The picker filters these; only the create row depends on the text.
    let with = |create: &[&'static str]| {
        let mut all = vec!["go:/home", "go:/home/me/work"];
        all.extend(create);
        all.push("go:/");
        all
    };
    assert_eq!(ids("wo"), with(&["create:wo"]));
    assert_eq!(ids("work"), with(&[]));
    // A path goes there; the daemon resolves `~`.
    assert_eq!(ids("~/x"), ["go:~/x"]);
    assert_eq!(ids("C:\\x"), ["go:C:\\x"]);
    // Not a name for one folder.
    assert_eq!(ids("a/b"), with(&[]));
}
