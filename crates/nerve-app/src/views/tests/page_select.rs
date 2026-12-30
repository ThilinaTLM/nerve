use gpui::TestAppContext;
use nerve_ui::selection::Pos;

use super::*;

#[gpui::test]
fn copies_plain_texts_and_markdown_in_page_order(cx: &mut TestAppContext) {
    cx.update(|cx| {
        cx.set_global(nerve_ui::Theme::new(nerve_ui::ThemeId::NerveDark));
        let docs = Docs::from([(
            "c1".to_string(),
            MarkdownDoc::new("Use **this** one", false),
        )]);
        let mut page = PageSelect::new();
        page.body.text("author-c1", "octocat");
        page.body.markdown("c1", &docs["c1"], cx);
        page.body.text("author-c2", "hubot");
        let texts = page.body.texts.borrow();
        (page.body.select).set(Pos::new(0, 0, 4), Pos::new(2, 0, 3), &*texts);
        drop(texts);
        assert_eq!(
            page.selected_text(&docs).as_deref(),
            Some("cat\n\nUse **this** one\n\nhub")
        );

        // A press in the header takes the selection from the body.
        page.pointer(
            Area::Header,
            Pointer::Down {
                position: gpui::Point::default(),
                clicks: 1,
                shift: false,
            },
        );
        assert_eq!(page.selected_text(&docs), None);
    });
}

#[gpui::test]
fn a_selection_follows_its_text_and_ends_with_it(cx: &mut TestAppContext) {
    cx.update(|_| {
        let mut page = PageSelect::new();
        page.body.text("b", "second");
        let texts = page.body.texts.borrow();
        (page.body.select).set(Pos::new(0, 0, 0), Pos::new(0, 0, 3), &*texts);
        drop(texts);

        page.begin();
        page.body.text("a", "first");
        page.body.text("b", "second");
        assert_eq!(page.selected_text(&Docs::new()).as_deref(), Some("sec"));

        page.begin();
        page.body.text("a", "first");
        assert_eq!(page.selected_text(&Docs::new()), None);
    });
}
