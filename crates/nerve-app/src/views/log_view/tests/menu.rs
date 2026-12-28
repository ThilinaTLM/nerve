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
            wrap: true,
            ..MenuContext::default()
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
            "Copy loaded output",
            "Select all",
            "---",
            "Wrap lines"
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
    assert_eq!(item(&lines, "Wrap lines").checked, Some(true));
}

#[test]
fn background_copy_items_disable_without_selection_or_output() {
    let lines = menu_model(
        &Target::Background,
        MenuContext {
            mac: true,
            ..MenuContext::default()
        },
    );
    assert_eq!(
        labels(&lines),
        [
            "Copy selection",
            "Copy loaded output",
            "Select all",
            "---",
            "Wrap lines"
        ]
    );
    assert!(item(&lines, "Select all").disabled);
    assert!(!item(&lines, "Wrap lines").disabled);
    assert_eq!(item(&lines, "Wrap lines").checked, Some(false));
    assert!(item(&lines, "Copy selection").disabled);
    assert!(item(&lines, "Copy loaded output").disabled);
    assert_eq!(item(&lines, "Copy selection").shortcut, Some("⌘C"));
}

#[test]
fn a_known_command_can_be_copied_and_selected_before_there_is_output() {
    let lines = menu_model(
        &Target::Background,
        MenuContext {
            command: Some("make build".into()),
            ..MenuContext::default()
        },
    );
    assert_eq!(
        item(&lines, "Copy command").action,
        MenuAction::CopyCommand("make build".into())
    );
    assert!(!item(&lines, "Select all").disabled);
}
