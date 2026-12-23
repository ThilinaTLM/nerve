use super::*;

fn run(status: LaunchStatus) -> LaunchRecord {
    LaunchRecord {
        id: "launch_1".into(),
        definition_id: None,
        name: None,
        display_name: None,
        project_id: None,
        cwd: "/w".into(),
        command: "pnpm dev".into(),
        status,
        started_at: "2026-01-01T00:00:00Z".into(),
        finished_at: None,
        error: None,
        exit_code: None,
        signal: None,
        restart_root_launch_id: None,
    }
}

fn at(text: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(text)
        .unwrap()
        .with_timezone(&Utc)
}

#[test]
fn running_work_spins_and_finished_work_is_an_icon() {
    assert_eq!(glyph_of(LaunchStatus::Starting), Glyph::Spinner);
    assert_eq!(glyph_of(LaunchStatus::Stopping), Glyph::Spinner);
    assert_eq!(
        glyph_of(LaunchStatus::Failed),
        Glyph::Icon(IconName::CircleX, Tone::Destructive)
    );
    assert_eq!(
        glyph_of(LaunchStatus::Completed),
        Glyph::Quiet(IconName::CircleCheck)
    );
}

#[test]
fn elapsed_runs_to_now_until_the_run_finishes() {
    let mut r = run(LaunchStatus::Running);
    assert_eq!(elapsed_ms(&r, at("2026-01-01T00:01:30Z")), Some(90_000));
    r.status = LaunchStatus::Completed;
    r.finished_at = Some("2026-01-01T00:00:05Z".into());
    assert_eq!(elapsed_ms(&r, at("2026-01-01T01:00:00Z")), Some(5_000));
    r.started_at = "garbage".into();
    assert_eq!(elapsed_ms(&r, at("2026-01-01T01:00:00Z")), None);
}

#[test]
fn elapsed_reads_as_seconds_then_a_clock() {
    assert_eq!(format_elapsed(42_900), "42s");
    assert_eq!(format_elapsed(187_000), "3:07");
    assert_eq!(format_elapsed(3_723_000), "1:02:03");
    assert_eq!(format_elapsed(-5), "0s");
}

#[test]
fn exit_facts_show_only_for_finished_runs_that_did_not_exit_cleanly() {
    let mut r = run(LaunchStatus::Running);
    r.exit_code = Some(1);
    assert_eq!(exit_label(&r), None);
    r.status = LaunchStatus::Failed;
    assert_eq!(exit_label(&r).as_deref(), Some("Exit 1"));
    r.exit_code = Some(0);
    assert_eq!(exit_label(&r), None);
    r.status = LaunchStatus::Cancelled;
    r.signal = Some("SIGTERM".into());
    assert_eq!(exit_label(&r).as_deref(), Some("Killed by SIGTERM"));
}
