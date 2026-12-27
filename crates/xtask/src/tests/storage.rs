use super::*;

fn parse(args: &str) -> Result<Copy, String> {
    let owned: Vec<String> = args.split_whitespace().map(str::to_owned).collect();
    let args: Vec<&String> = owned.iter().collect();
    copy_options(&args, Path::new("/checkout"), Path::new("/user"))
}

#[test]
fn a_copy_defaults_to_the_real_home_and_slot_one() {
    let copy = parse("").unwrap();
    assert_eq!(copy.from, Path::new("/user/.nerve"));
    assert_eq!(copy.to, Path::new("/checkout/local/slots/1/home"));
    assert!(!copy.keep_sign_ins);
    let selected = parse("--slot 2").unwrap();
    assert_eq!(selected.from, copy.from);
    assert_eq!(selected.to, Path::new("/checkout/local/slots/2/home"));
    assert_eq!(parse("--slot 100").unwrap().slot.unwrap().number, 100);
}

#[test]
fn the_options_come_in_either_order_and_sign_ins_are_kept_only_on_request() {
    for args in ["--from /archive --slot 4", "--slot 4 --from /archive"] {
        let copy = parse(args).unwrap();
        // On Windows this gets the current drive.
        assert_eq!(
            copy.from,
            std::path::absolute("/archive").unwrap(),
            "{args}"
        );
        assert_eq!(copy.to, Path::new("/checkout/local/slots/4/home"));
    }
    let kept = parse("--keep-oauth-sign-ins --slot 4").unwrap();
    assert!(kept.keep_sign_ins);
}

#[test]
fn malformed_duplicate_unknown_and_invalid_options_are_refused() {
    for bad in [
        "--from",
        "--from --slot 4",
        "--slot",
        "--from source --from other",
        "--slot 2 --slot 3",
        "--slot 2 --to destination",
        "source",
        "--slot 0",
        "--slot 101",
        "--slot 01",
        "--slot 1.5",
        "--slot invalid",
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }
}
