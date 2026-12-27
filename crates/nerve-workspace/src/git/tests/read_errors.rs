use nerve_git::cli::GitError;

use super::*;

#[test]
fn only_native_readers_give_a_detail() {
    let native = build(
        "api",
        "corrupt",
        Some("resolve upstream: couldn't parse revision \"origin/x\""),
        false,
    );
    assert_eq!(
        native.message,
        "Repository data looks corrupt or unsupported."
    );
    assert!(native.detail.unwrap().starts_with("resolve upstream"));
    assert_eq!(build("api", "io", Some(GENERIC), true).detail, None);

    let cli = GitError::Other("fatal: https://token@host/repo".into());
    let cli = read_error_from("api", &cli.into());
    assert_eq!(cli.category, "internal");
    assert_eq!(cli.detail, None);
    assert_eq!(cli.message, GENERIC);
}
