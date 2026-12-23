use super::*;

#[test]
fn zoom_reads_as_the_web_percentage_and_level() {
    assert_eq!(zoom_percent(16.), 100);
    assert_eq!(zoom_percent(18.), 113);
    assert_eq!(zoom_level_label(16.), "0");
    assert_eq!(zoom_level_label(18.), "+2");
    assert_eq!(zoom_level_label(14.), "-2");
}

#[test]
fn version_line_mentions_a_newer_release() {
    assert_eq!(version_label("0.44.2", None), ("v0.44.2".into(), false));
    assert_eq!(
        version_label("v0.44.2", Some("0.45.0")),
        ("v0.44.2 · v0.45.0 available".into(), true)
    );
    assert_eq!(
        version_label("0.45.0", Some("0.44.9")),
        ("v0.45.0".into(), false)
    );
    assert!(version_outdated("0.45.0-rc.1", "0.45.0"));
    assert!(!version_outdated("0.45.0", "0.45.0-rc.1"));
    assert!(version_outdated("0.45.0-rc.2", "0.45.0-rc.10"));
    assert!(!version_outdated("dev", "0.45.0"));
}
