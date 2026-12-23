use serde_json::{Value, json};

use super::*;

#[test]
fn project_columns_are_off_unless_a_page_was_switched_on() {
    assert_eq!(
        ProjectColumns::parse(&Value::Null),
        ProjectColumns::default()
    );
    assert_eq!(
        ProjectColumns::parse(&json!({ "general": true, "tools": "yes" })),
        ProjectColumns {
            general: true,
            tools: false
        }
    );
}

#[gpui::test]
fn project_column_choices_are_remembered_per_page(cx: &mut gpui::TestAppContext) {
    let home = std::env::temp_dir().join("nerve-gpui-project-columns");
    let _ = std::fs::remove_dir_all(&home);
    cx.update(|cx| {
        LocalStorage::init(&home, cx);
        set_shown(ColumnPage::Tools, true, cx);
        let columns = ProjectColumns::load(cx);
        assert!(!columns.shown(ColumnPage::General));
        assert!(columns.shown(ColumnPage::Tools));
    });
}
