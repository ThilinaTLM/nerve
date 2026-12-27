use super::*;

#[test]
fn only_a_strictly_newer_release_is_reported() {
    assert!(outdated("0.15.0", "0.16.0"));
    assert!(outdated("0.15.0", "1.0.0"));
    assert!(outdated("0.15.0", "0.15.1"));
    assert!(!outdated("0.15.0", "0.15.0"));
    assert!(!outdated("0.16.0", "0.15.0"));
}

#[test]
fn v_prefixes_and_build_metadata_are_ignored() {
    assert!(outdated("v0.15.0", "v0.16.0"));
    assert!(!outdated("0.15.0+local", "0.15.0+release"));
    assert_eq!(display_version("v0.15.0"), "v0.15.0");
    assert_eq!(display_version("0.15.0"), "v0.15.0");
}

#[test]
fn pre_releases_follow_semantic_precedence() {
    assert!(outdated("0.16.0-beta.1", "0.16.0"));
    assert!(outdated("0.16.0-beta.2", "0.16.0-beta.10"));
    assert!(!outdated("0.16.0", "0.16.0-beta.1"));
    assert!(!outdated("0.16.0-beta.alpha", "0.16.0-beta.2"));
}

#[test]
fn a_malformed_version_says_nothing() {
    assert!(!outdated("development", "0.16.0"));
    assert!(!outdated("0.15", "0.16.0"));
}
