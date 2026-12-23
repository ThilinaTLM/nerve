use super::*;
use nerve_client::contracts::FilesystemFileResponseType as Type;

fn response(editable: bool, revision: bool, truncated: bool) -> FilesystemFileResponse {
    let mut value = serde_json::json!({
        "projectId": "proj_1", "path": "/p/a.rs", "relativePath": "a.rs", "name": "a.rs",
        "size": 10, "mtimeMs": 1, "type": "text", "binary": false, "text": "fn main() {}",
        "truncated": truncated, "editable": editable,
    });
    if revision {
        value["revision"] = "a".repeat(64).into();
    }
    serde_json::from_value(value).unwrap()
}

#[test]
fn editable_needs_the_flag_and_a_revision() {
    assert!(FileDocument::new(response(true, true, false)).editable());
    assert!(!FileDocument::new(response(true, false, false)).editable());
    assert!(!FileDocument::new(response(false, true, false)).editable());
}

#[test]
fn read_only_reasons() {
    let doc = FileDocument::new(response(true, true, false));
    assert_eq!(doc.read_only_reason(), None);
    let truncated = FileDocument::new(response(false, false, true));
    assert!(truncated.read_only_reason().unwrap().contains("large file"));
    let link = FileDocument::new(response(false, true, false));
    assert!(link.read_only_reason().unwrap().contains("symbolic link"));
    let mut binary = response(false, false, false);
    binary.type_ = Type::Binary;
    binary.text = None;
    assert_eq!(FileDocument::new(binary).read_only_reason(), None);
}

#[test]
fn sizes() {
    assert_eq!(size_label(512.), "512 B");
    assert_eq!(size_label(1536.), "1.5 KB");
    assert_eq!(size_label(5. * 1024. * 1024.), "5.0 MB");
}
