use std::path::Path;

use serde_json::{Value, json};

use super::*;

/// A project with a link out of it and a link inside it.
fn project() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let base = tempfile::tempdir().unwrap();
    let base_path = base.path().realpath().unwrap();
    let (root, outside) = (base_path.join("project"), base_path.join("outside"));
    std::fs::create_dir_all(root.join("src/nested")).unwrap();
    std::fs::create_dir(&outside).unwrap();
    std::fs::write(root.join("src/a.txt"), "a").unwrap();
    std::fs::write(root.join("src/nested/b.txt"), "b").unwrap();
    std::fs::write(outside.join("secret.txt"), "s").unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
        std::os::unix::fs::symlink("a.txt", root.join("src/rel-link")).unwrap();
    }
    (base, root, outside)
}

fn read(root: &Path, path: &str) -> String {
    std::fs::read_to_string(root.join(path)).unwrap()
}

async fn create(root: &Path, request: Value) -> Result<Value, ServiceError> {
    let request = serde_json::from_value(request).unwrap();
    let entry = create_entry(root.to_path_buf(), request).await?;
    Ok(serde_json::to_value(entry).unwrap())
}

#[tokio::test]
async fn new_entries_stay_in_the_project_and_overwrite_nothing() {
    let (_base, root, _) = project();
    let request = |parent: &str, name: &str, kind: &str| json!({ "projectId": "p", "parentPath": parent, "name": name, "kind": kind });
    let file = create(&root, request("src", "index.ts", "file"))
        .await
        .unwrap();
    assert_eq!(
        file,
        json!({ "name": "index.ts", "path": "src/index.ts", "kind": "file", "symlink": false }),
    );
    let folder = json!({ "projectId": "p", "name": "docs", "kind": "directory" });
    assert_eq!(create(&root, folder.clone()).await.unwrap()["path"], "docs");
    create(&root, folder).await.unwrap_err();
    for name in ["../escape", "nested/name", "nested\\name", "."] {
        let error = create(&root, request("", name, "file")).await.unwrap_err();
        assert!(error.message.contains("single path segment"), "{name}");
    }
    create(&root, request("../outside", "escape.txt", "file"))
        .await
        .unwrap_err();
    create(&root, request("missing", "file.txt", "file"))
        .await
        .unwrap_err();
    #[cfg(unix)]
    {
        let error = create(&root, request("link", "escape.txt", "file"))
            .await
            .unwrap_err();
        assert!(error.message.contains("symbolic link"), "{}", error.message);
    }
}

#[cfg(unix)]
#[tokio::test]
async fn moving_refuses_existing_targets_itself_and_escapes() {
    let (_base, root, _) = project();
    let cases = [
        ("src/a.txt", "src/nested", "PROJECT_ENTRY_EXISTS"),
        ("src", "src/nested/src", "PROJECT_ENTRY_INTO_SELF"),
        ("src/a.txt", "link/a.txt", "FILE_PATH_OUTSIDE_PROJECT"),
        ("link/secret.txt", "s.txt", "FILE_PATH_OUTSIDE_PROJECT"),
        ("src/a.txt", "../x", "INVALID_PROJECT_PATH"),
    ];
    for (from, to, code) in cases {
        let error = move_entry(root.clone(), from.into(), to.into())
            .await
            .unwrap_err();
        assert_eq!(error.code, code, "{from} to {to}");
    }
    let moved = move_entry(root.clone(), "src/a.txt".into(), "src/nested/c.txt".into())
        .await
        .unwrap();
    assert_eq!(moved.path, "src/nested/c.txt");
    assert_eq!(read(&root, "src/nested/c.txt"), "a");
}

#[cfg(unix)]
#[tokio::test]
async fn copies_keep_links_as_links() {
    let (_base, root, _) = project();
    copy_entry(root.clone(), "src".into(), "copy".into())
        .await
        .unwrap();
    assert_eq!(read(&root, "copy/nested/b.txt"), "b");
    let link = std::fs::read_link(root.join("copy/rel-link")).unwrap();
    assert_eq!(link, Path::new("a.txt"));
    let error = copy_entry(root.clone(), "src".into(), "copy".into())
        .await
        .unwrap_err();
    assert_eq!(error.code, "PROJECT_ENTRY_EXISTS");
}

#[cfg(unix)]
#[tokio::test]
async fn deleting_follows_no_link_and_refuses_the_root() {
    let (_base, root, outside) = project();
    let paths = |paths: &[&str]| paths.iter().map(|p| (*p).to_string()).collect::<Vec<_>>();
    delete_entries(root.clone(), paths(&["src", "."]))
        .await
        .unwrap_err();
    let error = delete_entries(root.clone(), paths(&["link/secret.txt"]))
        .await
        .unwrap_err();
    assert_eq!(error.code, "FILE_PATH_OUTSIDE_PROJECT");
    assert!(root.join("src").exists());
    let deleted = delete_entries(root.clone(), paths(&["src", "link", "missing"]))
        .await
        .unwrap();
    assert_eq!(deleted, ["src", "link"]);
    assert!(!root.join("src").exists());
    assert!(outside.join("secret.txt").exists());
}

async fn upload(
    root: &Path,
    path: &str,
    overwrite: bool,
    files: &[(&str, &str)],
) -> Result<Vec<String>, ServiceError> {
    let request = Upload {
        project_id: "p".into(),
        path: path.into(),
        overwrite,
        files: files
            .iter()
            .map(|(name, text)| UploadFile {
                name: (*name).into(),
                data: text.as_bytes().to_vec(),
            })
            .collect(),
    };
    let entries = upload_files(root.to_path_buf(), request).await?;
    Ok(entries.into_iter().map(|entry| entry.path).collect())
}

#[tokio::test]
async fn uploads_write_everything_or_nothing() {
    let (_base, root, _) = project();
    let written = upload(&root, "src", false, &[("n.txt", "n"), ("d/e.txt", "e")])
        .await
        .unwrap();
    assert_eq!(written, ["src/n.txt", "src/d/e.txt"]);
    assert_eq!(read(&root, "src/d/e.txt"), "e");

    let conflict = [("new.txt", "x"), ("a.txt", "z")];
    let error = upload(&root, "src", false, &conflict).await.unwrap_err();
    assert_eq!(error.code, "PROJECT_ENTRY_EXISTS");
    assert!(!root.join("src/new.txt").exists());
    upload(&root, "src", true, &[("a.txt", "z")]).await.unwrap();
    assert_eq!(read(&root, "src/a.txt"), "z");

    let error = upload(&root, "", false, &[("../x", "x")])
        .await
        .unwrap_err();
    assert_eq!(error.code, "INVALID_UPLOAD_NAME");
    #[cfg(unix)]
    {
        let error = upload(&root, "link", false, &[("x", "x")])
            .await
            .unwrap_err();
        assert_eq!(error.code, "FILE_PATH_OUTSIDE_PROJECT");
    }
}

#[cfg(windows)]
#[tokio::test]
async fn drive_prefixes_never_leave_the_project() {
    let (_base, root, _) = project();
    for name in ["C:x", "C:/x", "src/C:x"] {
        let error = upload(&root, "", false, &[(name, "x")]).await.unwrap_err();
        assert_eq!(error.code, "INVALID_UPLOAD_NAME", "{name}");
    }
    let request = json!({ "projectId": "p", "name": "C:x", "kind": "file" });
    let error = create(&root, request).await.unwrap_err();
    assert_eq!(error.code, "INVALID_PROJECT_PATH");
}
