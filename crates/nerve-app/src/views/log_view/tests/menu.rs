use super::*;

fn labels(lines: &[MenuLine]) -> Vec<&'static str> {
    lines
        .iter()
        .map(|line| match line {
            MenuLine::Item(item) => item.label,
            MenuLine::Separator => "---",
        })
        .collect()
}

fn item<'a>(lines: &'a [MenuLine], label: &str) -> &'a MenuItem {
    lines
        .iter()
        .find_map(|line| match line {
            MenuLine::Item(item) if item.label == label => Some(item),
            _ => None,
        })
        .expect("menu item")
}

#[test]
fn a_line_with_a_link_offers_link_and_copy_actions() {
    let target = Target::Line {
        text: "see https://example.com".into(),
        link: Some("https://example.com".into()),
    };
    let lines = menu_model(
        &target,
        MenuContext {
            has_selection: true,
            has_output: true,
            mac: false,
        },
    );
    assert_eq!(
        labels(&lines),
        [
            "Open link",
            "Copy link",
            "---",
            "Copy selection",
            "Copy line",
            "Copy loaded output"
        ]
    );
    assert_eq!(
        item(&lines, "Copy line").action,
        MenuAction::CopyLine("see https://example.com".into())
    );
    assert_eq!(
        item(&lines, "Copy link").action,
        MenuAction::CopyLink("https://example.com".into())
    );
    assert_eq!(item(&lines, "Copy selection").shortcut, Some("Ctrl+C"));
    assert!(!item(&lines, "Copy selection").disabled);
}

#[test]
fn background_copy_items_disable_without_selection_or_output() {
    let lines = menu_model(
        &Target::Background,
        MenuContext {
            has_selection: false,
            has_output: false,
            mac: true,
        },
    );
    assert_eq!(labels(&lines), ["Copy selection", "Copy loaded output"]);
    assert!(item(&lines, "Copy selection").disabled);
    assert!(item(&lines, "Copy loaded output").disabled);
    assert_eq!(item(&lines, "Copy selection").shortcut, Some("⌘C"));
}

#[test]
fn the_command_row_copies_the_command_and_not_a_line() {
    let target = Target::Command {
        text: "make build".into(),
    };
    let lines = menu_model(
        &target,
        MenuContext {
            has_selection: false,
            has_output: true,
            mac: false,
        },
    );
    assert_eq!(
        labels(&lines),
        ["Copy selection", "Copy command", "Copy loaded output"]
    );
    assert_eq!(
        item(&lines, "Copy command").action,
        MenuAction::CopyCommand("make build".into())
    );
    assert!(!item(&lines, "Copy loaded output").disabled);
}
