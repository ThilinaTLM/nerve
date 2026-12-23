use super::*;

#[test]
fn failures_are_told_apart_by_the_systems_error() {
    let of = |error: &str| FailureKind::of(&format!("INTERNAL_ERROR: {error}"));
    let missing = "ENOENT: no such file or directory, stat '/nope'";
    assert_eq!(of(missing), FailureKind::NotFound);
    let denied = "EACCES: permission denied, scandir '/root'";
    assert_eq!(of(denied), FailureKind::Denied);
    assert_eq!(
        of("/etc/hosts is not a directory."),
        FailureKind::NotAFolder
    );
    assert!(matches!(of("boom"), FailureKind::Other(_)));
}
