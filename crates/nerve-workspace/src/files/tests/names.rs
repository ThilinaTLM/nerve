use super::*;

#[test]
fn windows_refuses_names_that_leave_the_folder_or_name_something_else() {
    for name in [
        "C:",
        "C:x",
        "a.txt:stream",
        "NUL",
        "nul.txt",
        "Con .log",
        "com1",
        "LPT0",
        "conout$",
        "a.",
        "a ",
        "a?b",
        "a\tb",
    ] {
        assert!(!is_new_segment(name, true), "{name:?}");
        assert!(is_new_segment(name, false), "{name:?} elsewhere");
    }
    for name in ["My project", ".config", "项目", "CONSOLE", "COM10", "null"] {
        assert!(is_new_segment(name, true), "{name:?}");
    }
    for name in ["", ".", "..", "a/b", "a\\b", "a\0b"] {
        assert!(!is_new_segment(name, false), "{name:?}");
    }
}
