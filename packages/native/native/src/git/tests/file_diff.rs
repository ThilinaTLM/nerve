use super::{document, validate_relative_path};

#[test]
fn classifies_text_and_binary_documents() {
    let text = document(b"hello\n".to_vec()).unwrap();
    assert_eq!(text.content.as_deref(), Some("hello\n"));
    assert!(!text.binary);

    let binary = document(vec![0, 1, 2]).unwrap();
    assert!(binary.content.is_none());
    assert!(binary.binary);
}

#[test]
fn rejects_uncontained_paths() {
    assert!(validate_relative_path("src/file.ts").is_ok());
    assert!(validate_relative_path("../outside").is_err());
    assert!(validate_relative_path("/absolute").is_err());
}
