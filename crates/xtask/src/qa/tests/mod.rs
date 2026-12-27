use super::*;

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| (*arg).to_owned()).collect()
}

#[test]
fn an_option_is_taken_out_wherever_it_stands() {
    let mut args = strings(&["hello", "--slot", "61"]);
    assert_eq!(option(&mut args, "--slot").unwrap().as_deref(), Some("61"));
    assert_eq!(args, ["hello"]);
    assert!(option(&mut strings(&["--slot"]), "--slot").is_err());
}

#[test]
fn the_developers_slot_is_refused() {
    let slot = Slot::new(&repository_root(), 1).unwrap();
    assert!(refuse_developers_slot(&slot).is_err());
}
