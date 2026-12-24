use super::*;
use crate::Slot;

fn mock() -> Mock {
    Mock::new("Test", Slot::RightDock, |_, _, _| unreachable!())
        .option("a", "A")
        .option("b", "B")
        .state("normal", "Normal")
        .state("empty", "Empty")
}

fn args(line: &str) -> Result<Args> {
    parse(line.split_whitespace().map(String::from), &mock())
}

#[test]
fn flags_choose_the_selection_and_reject_unknown_values() {
    let chosen = args("--option b --state empty --theme graphite --size panel --alone")
        .unwrap()
        .selection;
    assert_eq!(chosen.option, "b");
    assert_eq!(chosen.state, "empty");
    assert_eq!(chosen.theme(), ThemeId::Graphite);
    assert_eq!(chosen.size, Size::Panel);
    assert!(!chosen.framed);

    let error = args("--option c").err().unwrap().to_string();
    assert_eq!(error, "unknown option c; one of a, b, all");
}

#[test]
fn a_restart_restores_the_file_and_drops_what_the_mock_no_longer_has() {
    let file = std::env::temp_dir().join(format!("nerve-lab-test-{}.json", std::process::id()));
    let mut saved = Selection::first(&mock());
    saved.option = "gone".into();
    saved.state = "empty".into();
    saved.size = Size::Desktop;
    write(&file, &saved);
    let restored = args(&format!("--selection {}", file.display())).unwrap();
    std::fs::remove_file(&file).unwrap();
    assert_eq!(restored.selection.option, "a");
    assert_eq!(restored.selection.state, "empty");
    assert_eq!(restored.selection.size, Size::Desktop);
}

#[test]
fn a_phone_shows_one_option_at_a_time() {
    assert!(args("--option all").unwrap().selection.compares());
    let phone = args("--option all --size phone").unwrap().selection;
    assert_eq!(phone.option, "a");
}
