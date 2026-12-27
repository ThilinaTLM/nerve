use super::*;

fn parse(args: &[&str]) -> Result<Options, String> {
    Options::parse(args.iter().map(|arg| (*arg).to_owned()).collect())
}

#[test]
fn only_throwaway_slots_are_served() {
    assert_eq!(parse(&["--slot", "60"]).unwrap().slot, Some(60));
    for slot in ["1", "5", "59", "70", "x"] {
        assert!(parse(&["--slot", slot]).is_err(), "{slot}");
    }
}

#[test]
fn a_model_is_scripted_unless_live() {
    assert!(parse(&[]).unwrap().live.is_none());
    assert_eq!(
        parse(&["--live"]).unwrap().live.as_deref(),
        Some(LIVE_MODEL)
    );
    assert!(parse(&["--live", "--script", "a.json5"]).is_err());
    assert!(parse(&["--model", "x"]).is_err());
    assert!(parse(&["--resume"]).is_err());
}

#[test]
fn the_standard_script_is_valid() {
    let rules = fake_provider::rules(&parse(&[]).unwrap().script).unwrap();
    // The last rule answers whatever no other one does.
    assert!(rules.last().unwrap().when.matches(&Default::default()));
}
