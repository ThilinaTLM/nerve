use super::validate_branch_name;

#[test]
fn validates_branch_names_with_git_rules() {
    assert!(validate_branch_name("feature/native").unwrap());
    assert!(!validate_branch_name("bad..branch").unwrap());
    assert!(!validate_branch_name("").unwrap());
}
