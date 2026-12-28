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

#[cfg(unix)]
#[test]
fn a_background_process_holding_the_output_is_not_waited_for() {
    for script in [
        format!("sleep 30 & printf '{START}/opt/bin{END}'"),
        "sleep 30 & printf unfinished".to_owned(),
    ] {
        let mut command = Command::new("sh");
        command.args(["-c", &script]);
        let started = Instant::now();
        let output = read_until_end(command, Duration::from_millis(500)).unwrap();
        assert!(output.ends_with(END) || output == "unfinished", "{output}");
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}
