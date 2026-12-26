use super::*;

fn args(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

#[test]
fn a_rehearsal_needs_a_source_an_isolated_slot_and_known_options() {
    for bad in [
        "",
        "--from /tmp/home --slot 1",
        "--from x --slot 2 --corrupt unknown",
        "--from x --slot 2 --slot 3",
        "--from x --slot 2 --nope",
        "--from --slot 2",
    ] {
        assert!(rehearse_options(&args(bad)).is_err(), "{bad}");
    }
    let (options, keep) = rehearse_options(&args(
        "-- --from /tmp/home --slot 3 --keep --force-reset --corrupt message",
    ))
    .unwrap();
    assert_eq!(options.slot, 3);
    assert_eq!(options.corrupt, Some(Corruption::Message));
    assert!(keep && options.force_reset);
}
