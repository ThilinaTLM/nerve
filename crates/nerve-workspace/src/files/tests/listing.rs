use std::path::Path;

use serde_json::{Value, json};

use super::*;

async fn page(
    listings: &ProjectListings,
    root: &Path,
    params: Value,
) -> Result<Value, ServiceError> {
    let mut request = json!({ "projectId": "p" });
    for (key, value) in params.as_object().unwrap() {
        request[key] = value.clone();
    }
    let request = serde_json::from_value(request).unwrap();
    let page = listings.page(root.to_path_buf(), request).await?;
    Ok(serde_json::to_value(page).unwrap())
}

fn field(page: &Value, key: &str) -> Vec<String> {
    page["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry[key].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn pages_are_ordered_and_stable() {
    let root = tempfile::tempdir().unwrap();
    for name in ["node_modules", ".git", "src"] {
        std::fs::create_dir(root.path().join(name)).unwrap();
    }
    for name in [".env", "file10.ts", "file2.ts", "src/nested.ts"] {
        std::fs::write(root.path().join(name), "").unwrap();
    }
    let listings = ProjectListings::default();
    let first = page(&listings, root.path(), json!({ "limit": 3 }))
        .await
        .unwrap();
    assert_eq!(field(&first, "name"), [".git", "node_modules", "src"]);
    let next = json!({ "limit": 3, "cursor": first["nextCursor"] });
    let second = page(&listings, root.path(), next).await.unwrap();
    assert_eq!(field(&second, "name"), [".env", "file2.ts", "file10.ts"]);
    assert!(second.get("nextCursor").is_none());
    let nested = page(&listings, root.path(), json!({ "path": "src" }))
        .await
        .unwrap();
    assert_eq!(field(&nested, "path"), ["src/nested.ts"]);
}

#[tokio::test]
async fn unsafe_paths_and_bad_cursors_are_refused() {
    let root = tempfile::tempdir().unwrap();
    let listings = ProjectListings::default();
    let absolute = root.path().to_string_lossy().into_owned();
    for params in [
        json!({ "path": "../other" }),
        json!({ "path": absolute }),
        json!({ "cursor": "not-a-cursor" }),
    ] {
        page(&listings, root.path(), params).await.unwrap_err();
    }
}

#[tokio::test]
async fn a_cached_listing_belongs_to_its_project_root() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("sub")).unwrap();
    std::fs::write(root.path().join("sub/a.txt"), "a").unwrap();
    let listings = ProjectListings::default();
    let parent = page(&listings, root.path(), json!({ "path": "sub" }))
        .await
        .unwrap();
    let nested = page(&listings, &root.path().join("sub"), json!({}))
        .await
        .unwrap();
    assert_eq!(field(&parent, "path"), ["sub/a.txt"]);
    assert_eq!(field(&nested, "path"), ["a.txt"]);
}

#[cfg(unix)]
#[tokio::test]
async fn links_out_of_the_project_are_not_classified() {
    use std::os::unix::fs::symlink;
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("target.txt"), "target").unwrap();
    std::fs::write(outside.path().join("outside.txt"), "outside").unwrap();
    symlink(
        root.path().join("target.txt"),
        root.path().join("inside-link"),
    )
    .unwrap();
    symlink(
        outside.path().join("outside.txt"),
        root.path().join("outside-link"),
    )
    .unwrap();
    symlink(root.path().join("missing"), root.path().join("broken-link")).unwrap();
    let listed = page(&ProjectListings::default(), root.path(), json!({}))
        .await
        .unwrap();
    let kind = |name: &str| {
        let entries = listed["entries"].as_array().unwrap();
        let entry = entries.iter().find(|entry| entry["name"] == name).unwrap();
        (
            entry["kind"].as_str().unwrap().to_owned(),
            entry["symlink"] == true,
        )
    };
    assert_eq!(kind("inside-link"), ("file".to_owned(), true));
    assert_eq!(kind("outside-link").0, "other");
    assert_eq!(kind("broken-link").0, "other");
}
