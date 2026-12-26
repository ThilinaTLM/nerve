use super::*;

#[test]
fn code_outside_an_extension_may_not_name_it() {
    let text = "// jira is fine here\nlet a = \"Jira\";\nlet b = ImageGeneration;\n";
    assert_eq!(violations("crates/nerve-core/src/a.rs", text).len(), 1);
    assert!(violations("crates/nerve-extensions/src/a.rs", text).is_empty());
    assert!(violations("crates/nerve-core/src/tests/a.rs", text).is_empty());
}
