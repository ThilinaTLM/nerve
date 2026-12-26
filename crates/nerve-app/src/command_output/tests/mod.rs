use super::*;

#[test]
fn title_prefers_the_commands_first_line_then_its_id() {
    assert_eq!(title("  make build\nsecond line", "bash_1"), "make build");
    assert_eq!(title("   \n", "bash_1"), "Bash · bash_1");
}
