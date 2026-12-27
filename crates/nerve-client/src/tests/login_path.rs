use super::*;

#[test]
fn the_login_path_goes_first_without_repeats() {
    let output = format!("motd\n{START}/opt/bin:/usr/bin{END}");
    assert_eq!(
        merge(&output, "/usr/bin:/bin"),
        Some("/opt/bin:/usr/bin:/bin".into())
    );
}

#[test]
fn nothing_changes_without_markers_or_news() {
    assert_eq!(merge("/opt/bin", "/bin"), None);
    assert_eq!(merge(&format!("{START}{END}"), "/bin"), None);
    assert_eq!(merge(&format!("{START}/bin{END}"), "/bin"), None);
}
