//! No syntax highlighting in a browser yet: the grammars are C and need a
//! libc. Code shows as plain text.

use nerve_ui::components::SyntaxSpans;

use super::Lang;

pub(super) fn compute(_lang: Lang, _code: &str) -> Option<SyntaxSpans> {
    None
}
