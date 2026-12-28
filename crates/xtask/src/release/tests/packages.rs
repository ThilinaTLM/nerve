use super::*;

#[test]
fn a_tag_never_moves_back() {
    let tag = |version, tag, current| publish_dist_tag(version, tag, current).unwrap();
    assert_eq!(tag("0.45.0", "next", ""), "next");
    assert_eq!(tag("0.45.0", "next", "0.44.9"), "next");
    assert_eq!(tag("0.45.0", "next", "0.45.0"), "next");
    assert_eq!(tag("0.44.3", "next", "0.45.0"), "staging-0.44");
    assert_eq!(tag("0.44.3", "latest", "0.45.0"), "stable-0.44");
}

#[test]
fn platform_packages_come_before_the_packages_that_pin_them() {
    let names: Vec<String> = release_packages("1.0.0")
        .into_iter()
        .map(|p| p.name)
        .collect();
    let at = |name: &str| names.iter().position(|n| n == name).unwrap();
    assert_eq!(names.len(), 19);
    assert!(at("@nervekit/gpui-win32-arm64-msvc") < at("@nervekit/desktop"));
    assert!(at("@nervekit/server-darwin-x64") < at("@nervekit/server"));
    assert!(at("@nervekit/web-linux-arm64") < at("@nervekit/web"));
    assert!(at("@nervekit/extension-api") < at("@nervekit/extension-sdk"));
}

#[test]
fn the_android_app_is_a_release_file_but_no_npm_package() {
    assert_eq!(release_files("1.0.0").len(), 20);
    assert!(release_files("1.0.0").contains(&"nerve-android-1.0.0.apk".to_owned()));
}

#[test]
fn checksum_lines_are_strict() {
    let hash = "a".repeat(64);
    let good = format!("{hash}  x.tgz\n");
    assert_eq!(parse_checksums(&good).unwrap()["x.tgz"], hash);
    assert!(parse_checksums(&format!("{good}{good}")).is_err());
    assert!(parse_checksums("abc  x.tgz\n").is_err());
}
