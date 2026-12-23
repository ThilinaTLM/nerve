//! The code editor without tree-sitter: plain text and no folds.

use nerve_ui::code_editor::SyntaxFactory;
use nerve_ui::components::SyntaxSpans;

pub fn factory() -> SyntaxFactory {
    std::rc::Rc::new(|_| None)
}

pub async fn spans_of(
    _lang: &str,
    _text: &str,
    _executor: &gpui::BackgroundExecutor,
) -> Option<SyntaxSpans> {
    None
}
