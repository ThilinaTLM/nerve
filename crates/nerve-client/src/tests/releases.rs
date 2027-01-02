use super::*;

#[test]
fn releases_are_ordered_by_number() {
    assert!(is_newer("0.47.10", "0.47.9"));
    assert!(is_newer("1.0.0", "0.47.9"));
    assert!(!is_newer("0.47.9", "0.47.9"));
    assert!(!is_newer("0.46.9", "0.47.0"));
}

/// The version comes from a server and ends up in a link.
#[test]
fn what_is_not_a_release_is_never_newer() {
    for version in ["", "1.0", "1.0.0.0", "9.9.9/../evil", "9.9.9-dev"] {
        assert!(!is_newer(version, "0.1.0"), "{version}");
    }
}
