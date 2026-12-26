//! The seam between the editor engine and a syntax highlighter. The app
//! implements [`CodeSyntax`] (tree-sitter lives in `nerve-app`); this module
//! adapts it to the engine's highlighter trait and maps roles to theme colors.

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui::{Context, FontStyle, HighlightStyle, SharedString, Window};
use gpui_base::input::{
    EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter,
};

use super::Rope;
use crate::components::SyntaxRole;
use crate::theme::SyntaxColors;

/// A replacement of text, as the engine reports it. Positions are
/// `(row, byte column)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextEdit {
    pub start_byte: usize,
    pub old_end_byte: usize,
    pub new_end_byte: usize,
    pub start: (usize, usize),
    pub old_end: (usize, usize),
    pub new_end: (usize, usize),
}

/// An incremental syntax highlighter and fold source for one document.
pub trait CodeSyntax {
    /// The document was replaced.
    fn reset(&mut self, text: &Rope);
    /// `edit` was applied; `text` is the document right after it.
    fn edit(&mut self, edit: TextEdit, text: &Rope);
    /// True while a parse runs in the background. The editor repaints and
    /// recomputes folds when it clears.
    fn busy(&self) -> Arc<AtomicBool>;
    /// Ordered, non-overlapping roles inside `range`; gaps are plain text.
    fn runs(&self, range: Range<usize>) -> Vec<(Range<usize>, SyntaxRole)>;
    /// Every foldable `(start_line, end_line)` pair.
    fn folds(&self, text: &Rope) -> Vec<(usize, usize)>;
    /// Foldable pairs touching the lines of the byte `range`.
    fn folds_for_edit(&self, range: Range<usize>, text: &Rope) -> Vec<(usize, usize)>;
}

/// Creates the highlighter for a language name, if there is one.
pub type SyntaxFactory = Rc<dyn Fn(&str) -> Option<Box<dyn CodeSyntax>>>;

pub(super) struct Adapter {
    pub language: SharedString,
    pub inner: Box<dyn CodeSyntax>,
}

impl InputHighlighter for Adapter {
    fn language(&self) -> SharedString {
        self.language.clone()
    }

    fn update(
        &mut self,
        edit: Option<InputEdit>,
        text: &Rope,
        folding: bool,
        window: &mut Window,
        cx: &mut Context<EditorState>,
    ) {
        match edit {
            // A whole-document replacement starts over; the old tree is useless.
            Some(e) if e.start_byte > 0 || e.new_end_byte != text.len() => {
                self.inner.edit(convert(e), text)
            }
            _ => self.inner.reset(text),
        }
        let busy = self.inner.busy();
        if !busy.load(Ordering::Acquire) {
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            while busy.load(Ordering::Acquire) {
                cx.background_executor()
                    .timer(Duration::from_millis(40))
                    .await;
            }
            this.update_in(cx, |state, window, cx| {
                // Rebuilds the fold candidates from the finished tree.
                state.set_folding(folding, window, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn styles(
        &self,
        range: &Range<usize>,
        resolver: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        let mut out = Vec::new();
        let mut at = range.start;
        for (r, role) in self.inner.runs(range.clone()) {
            let (s, e) = (r.start.max(at), r.end.min(range.end));
            if s >= e {
                continue;
            }
            if s > at {
                out.push((at..s, HighlightStyle::default()));
            }
            out.push((s..e, resolver.style(role_name(role)).unwrap_or_default()));
            at = e;
        }
        if at < range.end {
            out.push((at..range.end, HighlightStyle::default()));
        }
        out
    }

    fn fold_ranges(&self, text: &Rope) -> Vec<FoldRange> {
        pairs(self.inner.folds(text))
    }

    fn fold_ranges_for_edit(&self, range: Range<usize>, text: &Rope) -> Vec<FoldRange> {
        pairs(self.inner.folds_for_edit(range, text))
    }
}

fn pairs(folds: Vec<(usize, usize)>) -> Vec<FoldRange> {
    folds
        .into_iter()
        .filter(|(s, e)| s < e)
        .map(|(s, e)| FoldRange::new(s, e))
        .collect()
}

fn convert(e: InputEdit) -> TextEdit {
    TextEdit {
        start_byte: e.start_byte,
        old_end_byte: e.old_end_byte,
        new_end_byte: e.new_end_byte,
        start: (e.start_position.row, e.start_position.column),
        old_end: (e.old_end_position.row, e.old_end_position.column),
        new_end: (e.new_end_position.row, e.new_end_position.column),
    }
}

fn role_name(role: SyntaxRole) -> &'static str {
    match role {
        SyntaxRole::Variable => "variable",
        SyntaxRole::Punctuation => "punctuation",
        SyntaxRole::Comment => "comment",
        SyntaxRole::Keyword => "keyword",
        SyntaxRole::String => "string",
        SyntaxRole::Number => "number",
        SyntaxRole::Function => "function",
        SyntaxRole::Type => "type",
        SyntaxRole::Property => "property",
        SyntaxRole::Added => "added",
        SyntaxRole::Removed => "removed",
        SyntaxRole::Changed => "changed",
        SyntaxRole::Link => "link",
        SyntaxRole::Strong => "strong",
        SyntaxRole::Emphasis => "emphasis",
    }
}

/// Theme `syntax` colors for the engine; comments are italic.
pub(super) struct Resolver(pub SyntaxColors);

impl HighlightStyleResolver for Resolver {
    fn style(&self, name: &str) -> Option<HighlightStyle> {
        let c = &self.0;
        let color = match name {
            "variable" => c.variable,
            "punctuation" => c.punctuation,
            "comment" => c.comment,
            "keyword" => c.keyword,
            "string" => c.string,
            "number" => c.number,
            "function" => c.function,
            "type" => c.r#type,
            "property" => c.property,
            "added" => c.added,
            "removed" => c.removed,
            "changed" => c.changed,
            "link" => c.link,
            _ => c.plain,
        };
        Some(HighlightStyle {
            color: Some(color),
            font_style: (name == "comment" || name == "emphasis").then_some(FontStyle::Italic),
            ..Default::default()
        })
    }
}
