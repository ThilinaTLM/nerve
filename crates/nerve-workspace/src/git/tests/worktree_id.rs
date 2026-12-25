use super::*;

#[test]
fn ids_are_slugs_of_the_branch() {
    assert_eq!(
        worktree_id_from_branch("Feature/New UI!", "api", false),
        "feature-new-ui"
    );
    assert_eq!(
        worktree_id_from_branch("fix", "My Repo", true),
        "my-repo-fix"
    );
    assert_eq!(worktree_id_from_branch("...", "r", true), "");
    assert_eq!(
        worktree_slug(&format!("{}-tail", "a".repeat(99))),
        "a".repeat(99)
    );
    assert!(is_valid_worktree_id("a.b_c-1"));
    for bad in ["", "-a", "a.", "A"] {
        assert!(!is_valid_worktree_id(bad));
    }
}
