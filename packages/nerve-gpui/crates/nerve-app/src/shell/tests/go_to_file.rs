use gpui::TestAppContext;

use super::*;
use crate::settings::api::fake;

#[gpui::test]
fn the_found_file_opens_at_the_typed_line(cx: &mut TestAppContext) {
    let hub = fake::hub(cx);
    hub.update(cx, |hub, cx| {
        hub.select_project("proj_a".into(), cx);
        hub.open_file("src/open.rs", None, cx);
    });
    let (view, cx) = cx.add_window_view(|window, cx| {
        GoToFile::new(hub.clone(), Rc::new(|_, _, _, _| {}), window, cx)
    });
    let highlighted = |view: &GoToFile, cx: &App| view.picker.read(cx).highlighted_id().cloned();
    view.update_in(cx, |view, window, cx| {
        assert_eq!(highlighted(view, cx).as_deref(), Some("src/open.rs"));
        view.set_query("abc", cx);
        view.matches = ["src/abc.rs", "lib/abcd.rs"]
            .map(|path| PathMatch {
                path: path.into(),
                matched: Vec::new(),
            })
            .to_vec();
        view.loading = false;
        view.show_rows(true, cx);
        // The line does not search again or change the rows.
        view.set_query("abc:42", cx);
        assert!(!view.loading);
        let path = highlighted(view, cx).expect("a found file");
        view.choose(&path, false, window, cx);
    });
    let file = hub.read_with(cx, |hub, cx| hub.tabs(cx).active_file().cloned());
    let file = file.expect("a file tab");
    assert_eq!((file.path.as_str(), file.line), ("src/abc.rs", Some(42)));
}
