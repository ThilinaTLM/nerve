use super::*;

#[test]
fn a_kind_belongs_to_the_extension_with_the_longest_id_prefix() {
    let owner = |kind| {
        let known = [("git", "Git"), ("git-hub", "GitHub"), ("jira", "Jira")];
        prefix_owner(kind, known.into_iter())
    };
    assert_eq!(owner("jira"), Some("Jira"));
    assert_eq!(owner("git-hub-enterprise"), Some("GitHub"));
    assert_eq!(owner("git-lab"), Some("Git"));
    assert_eq!(owner("gitea"), None);
}
