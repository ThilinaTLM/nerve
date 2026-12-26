use super::*;

fn parsed(text: &str) -> (String, Option<u32>) {
    let query = FileQuery::parse(text);
    (query.path, query.line)
}

#[test]
fn a_trailing_line_is_not_part_of_the_path() {
    assert_eq!(parsed("src/app.ts:42"), ("src/app.ts".into(), Some(42)));
    assert_eq!(parsed("app:7:3"), ("app".into(), Some(7)));
    assert_eq!(parsed("app:"), ("app".into(), None));
    assert_eq!(parsed("app:0"), ("app:0".into(), None));
    assert_eq!(parsed("app:x"), ("app:x".into(), None));
    assert_eq!(parsed(" plain "), ("plain".into(), None));
    assert_eq!(parsed(":12"), (String::new(), Some(12)));
}

#[test]
fn recent_files_are_newest_first_after_the_active_one() {
    let recent = |open: &[&str], active| recent_files(open.iter().copied(), active);
    assert_eq!(recent(&["a", "b", "c", "b"], Some("a")), ["a", "b", "c"]);
    assert_eq!(recent(&["a", "b", "c"], None), ["c", "b", "a"]);
    assert_eq!(recent(&["a"], Some("elsewhere")), ["a"]);
}
