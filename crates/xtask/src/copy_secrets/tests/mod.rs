use super::*;

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| (*arg).to_owned()).collect()
}

#[test]
fn a_slot_becomes_the_target_home() {
    let args = strings(&["--slot", "72", "--source", "/s", "--access-tokens"]);
    let passed = arguments(&args).unwrap();
    assert_eq!(passed[..3], strings(&["--from", "/s", "--to"])[..]);
    let target = std::path::Path::new(&passed[3]);
    assert!(target.ends_with("slots/72/home"), "{passed:?}");
    assert_eq!(passed[4], "--access-tokens");
}

#[test]
fn credentials_never_go_to_an_unnamed_slot_or_slot_one() {
    assert!(arguments(&strings(&["--source", "/s"])).is_err());
    assert!(arguments(&strings(&["--slot", "1"])).is_err());
}
