use std::path::Path;

use nerve_contracts::decode;
use serde_json::{Value, json};

use super::*;

async fn read_file(root: &Path, path: &str) -> Value {
    let query = decode(&json!({ "projectId": "proj_test", "path": path })).unwrap();
    let file = file_content(root.to_path_buf(), query).await.unwrap();
    serde_json::to_value(file).unwrap()
}

async fn save(
    root: &Path,
    path: &str,
    text: &str,
    revision: &Value,
) -> Result<Value, ServiceError> {
    let request = json!({
        "projectId": "proj_test", "path": path, "text": text, "expectedRevision": revision,
    });
    save_file_content(root.to_path_buf(), request)
        .await
        .map(|file| serde_json::to_value(file).unwrap())
}

#[tokio::test]
async fn files_are_read_by_their_kind() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("hello.txt"), "hello\nworld").unwrap();
    std::fs::write(root.path().join("clip.MP4"), "not really a video").unwrap();
    std::fs::write(root.path().join("demo.HTM"), "<html></html>").unwrap();
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg"/>"#;
    std::fs::write(root.path().join("icon.svg"), svg).unwrap();

    let text = read_file(root.path(), "hello.txt").await;
    assert_eq!(text["type"], "text");
    assert_eq!(text["text"], "hello\nworld");
    assert_eq!(text["relativePath"], "hello.txt");
    assert_eq!(text["editable"], true);

    let video = read_file(root.path(), "clip.MP4").await;
    assert_eq!(video["type"], "video");
    assert_eq!(video["mimeType"], "video/mp4");
    assert_eq!(video["size"].as_f64(), Some(18.0));
    assert_eq!(video["editable"], false);
    assert!(video.get("dataBase64").is_none());

    for name in ["demo.HTM", "icon.svg"] {
        let file = read_file(root.path(), name).await;
        assert_eq!(file["type"], "text", "{name}");
        assert_eq!(file["editable"], true, "{name}");
    }
}

#[tokio::test]
async fn saving_refuses_stale_binary_large_and_outside_writes() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let path = root.path().join("hello.txt");
    std::fs::write(&path, "before").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
    }
    let loaded = read_file(root.path(), "hello.txt").await;
    let saved = save(root.path(), "hello.txt", "after\n", &loaded["revision"])
        .await
        .unwrap();
    assert_eq!(saved["text"], "after\n");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "after\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o640);
    }

    let stale = save(root.path(), "hello.txt", "stale", &loaded["revision"])
        .await
        .unwrap_err();
    assert_eq!(
        (stale.status, stale.code.as_str()),
        (409, "FILE_REVISION_CONFLICT")
    );

    let base = read_file(root.path(), "hello.txt").await["revision"].clone();
    let (first, second) = tokio::join!(
        save(root.path(), "hello.txt", "first", &base),
        save(root.path(), "hello.txt", "second", &base),
    );
    assert_ne!(first.is_ok(), second.is_ok());

    std::fs::write(root.path().join("binary.dat"), [0, 1, 2]).unwrap();
    let binary = read_file(root.path(), "binary.dat").await;
    assert_eq!(binary["editable"], false);
    let error = save(root.path(), "binary.dat", "text", &saved["revision"])
        .await
        .unwrap_err();
    assert_eq!(error.code, "FILE_NOT_EDITABLE");

    let large = "é".repeat(MAX_EDITABLE_FILE_BYTES as usize);
    let error = save(root.path(), "hello.txt", &large, &saved["revision"])
        .await
        .unwrap_err();
    assert!(error.message.contains("edit limit"), "{}", error.message);

    let escape = outside.path().join("escape.txt");
    let error = save(
        root.path(),
        &escape.to_string_lossy(),
        "escape",
        &json!("0".repeat(64)),
    )
    .await
    .unwrap_err();
    assert!(
        error.message.contains("escapes the project"),
        "{}",
        error.message
    );
}

async fn attach(images: &Path, request: Value) -> Result<String, ServiceError> {
    let saved = save_attachment(images.to_path_buf(), request).await?;
    Ok(saved.path)
}

fn name_of(path: &str) -> String {
    Path::new(path)
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

#[tokio::test]
async fn attachments_get_short_private_names() {
    let images = tempfile::tempdir().unwrap();
    let request = json!({
        "name": "../../Report.PDF", "type": "application/pdf", "dataBase64": "AP8BAg==",
    });
    let path = attach(images.path(), request).await.unwrap();
    let name = name_of(&path);
    assert!(
        name.starts_with("report-") && name.ends_with("Z.pdf"),
        "{name}"
    );
    assert!(Path::new(&path).starts_with(images.path()));
    assert_eq!(std::fs::read(&path).unwrap(), [0, 255, 1, 2]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    let image = json!({ "name": "pasted", "type": "image/png", "dataBase64": "AP8BAg==" });
    let image = attach(images.path(), image).await.unwrap();
    assert!(name_of(&image).ends_with(".png"));
    let empty = json!({ "name": "empty.txt", "type": "", "dataBase64": "" });
    let empty = attach(images.path(), empty).await.unwrap();
    assert_eq!(std::fs::metadata(empty).unwrap().len(), 0);
}

#[tokio::test]
async fn attachments_of_one_second_never_overwrite() {
    let images = tempfile::tempdir().unwrap();
    let request = json!({ "name": "image.png", "type": "image/png", "dataBase64": "b25l" });
    let mut paths = Vec::new();
    for _ in 0..3 {
        paths.push(attach(images.path(), request.clone()).await.unwrap());
    }
    paths.sort();
    paths.dedup();
    assert_eq!(paths.len(), 3);
}

#[tokio::test]
async fn malformed_and_oversized_attachments_are_refused() {
    let images = tempfile::tempdir().unwrap();
    for data in ["not base64!", "a===", "AAAA\n"] {
        let error = attach(images.path(), json!({ "dataBase64": data }))
            .await
            .unwrap_err();
        assert_eq!(error.code, "INVALID_ATTACHMENT", "{data:?}");
    }
    let oversized = "A".repeat((ATTACHMENT_UPLOAD_MAX_BYTES + 1).div_ceil(3) * 4);
    let error = attach(images.path(), json!({ "dataBase64": oversized }))
        .await
        .unwrap_err();
    assert_eq!(error.status, 413);
    assert!(error.message.contains("20 MiB"));
}
