use super::*;
use crate::git::test_support::Fixture;

#[tokio::test]
async fn lists_remote_urls_and_is_empty_on_failure() {
    let fixture = Fixture::new();
    assert_eq!(remote_urls(&fixture.path).await, Vec::<String>::new());
    fixture.git(&["remote", "add", "origin", "git@example.invalid:a/b.git"]);
    fixture.git(&["remote", "add", "other", "/path with space"]);
    assert_eq!(
        remote_urls(&fixture.path).await,
        ["git@example.invalid:a/b.git", "/path with space"]
    );
    assert!(remote_urls(&fixture.root.join("missing")).await.is_empty());
}
