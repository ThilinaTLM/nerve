use super::*;

#[test]
fn badges_are_known_by_their_address_on_any_host() {
    for address in [
        "https://github.com/o/r/actions/workflows/ci.yml/badge.svg?branch=main",
        "https://img.shields.io/npm/v/%40scope%2Fname?logo=npm",
        "https://badge.fury.io/js/x.svg",
        "https://badgen.net/npm/v/x",
        "https://codecov.io/gh/o/r/graph/badge.svg?token=x",
        "https://gitlab.example.com/o/r/badges/main/pipeline.svg",
    ] {
        assert!(is_badge_address(address), "{address}");
    }
    for address in [
        "http://img.shields.io/a.svg",
        "https://x.test/photo.png?name=badge",
        "https://user:pass@x.test/badge.svg",
        "badge.svg",
        "file:///badge.svg",
    ] {
        assert!(!is_badge_address(address), "{address}");
    }
}
