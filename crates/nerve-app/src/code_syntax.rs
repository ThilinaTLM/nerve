//! The code editor's syntax engine: an incremental tree-sitter parse with no
//! size budget (the transcript's highlighter in `markdown/highlight.rs` caps
//! at 8,000 characters). It shares that module's grammars, highlight queries
//! and capture-to-role table, so colors match transcript code blocks.
//!
//! Small documents parse on the spot; large ones parse on a thread (in a
//! browser, which has none here, in short slices between frames) while the
//! editor shows plain text, then repaint. Edits reparse incrementally from
//! the previous tree. Highlights are queried per visible range, and fold
//! ranges come from the tree's multi-line block nodes.

use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{AppContext as _, AsyncApp};
use nerve_ui::code_editor::{CodeSyntax, Rope, SyntaxFactory, TextEdit, row_of};
use nerve_ui::components::{SyntaxRole, SyntaxSpans};
#[cfg(target_family = "wasm")]
use std::ops::ControlFlow;
#[cfg(target_family = "wasm")]
use tree_sitter::ParseState;
use tree_sitter::{
    InputEdit, Language, Node, ParseOptions, Parser, Point, Query, QueryCursor, StreamingIterator,
    Tree,
};

use crate::markdown::highlight::{capture_role, grammar};

/// Documents up to this size parse synchronously.
const SYNC_PARSE_BYTES: usize = if cfg!(target_family = "wasm") {
    32 * 1024
} else {
    256 * 1024
};

/// The factory the editor takes: a highlighter per language name.
pub fn factory() -> SyntaxFactory {
    std::rc::Rc::new(|name| TreeSitterSyntax::new(name).map(|s| Box::new(s) as Box<dyn CodeSyntax>))
}

/// The syntax spans of `text`, computed off the UI thread, or between frames
/// in a browser.
pub async fn spans_of(lang: &'static str, text: String, cx: &AsyncApp) -> Option<SyntaxSpans> {
    let executor = cx.background_executor().clone();
    let spans = async move {
        let mut syntax = TreeSitterSyntax::new(lang)?;
        syntax.reset(&Rope::from(text.as_str()));
        let busy = syntax.busy();
        while busy.load(Ordering::Acquire) {
            executor.timer(Duration::from_millis(10)).await;
        }
        Some(syntax.runs(0..text.len()).into())
    };
    #[cfg(not(target_family = "wasm"))]
    let spans = cx.background_spawn(spans);
    spans.await
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FoldStyle {
    /// A closing line (`}`) stays visible under the fold.
    Braces,
    /// The block ends at its last line; the line after stays visible.
    Indent,
}

#[derive(Default)]
struct Shared {
    tree: Option<Tree>,
    /// Bumped by every edit and reset; a background parse older than this is
    /// discarded and redone.
    generation: u64,
    latest: Rope,
}

pub struct TreeSitterSyntax {
    language: Language,
    query: Arc<Query>,
    roles: Arc<Vec<Option<SyntaxRole>>>,
    fold_style: FoldStyle,
    parser: Parser,
    shared: Arc<Mutex<Shared>>,
    busy: Arc<AtomicBool>,
    text: Rope,
}

impl TreeSitterSyntax {
    pub fn new(name: &str) -> Option<Self> {
        let (language, highlights) = grammar(name)?;
        let query = match Query::new(&language, &highlights) {
            Ok(query) => query,
            Err(error) => {
                tracing::error!("editor highlight query for {name}: {error}");
                return None;
            }
        };
        let roles = query
            .capture_names()
            .iter()
            .map(|capture| capture_role(capture))
            .collect();
        let mut parser = Parser::new();
        parser.set_language(&language).ok()?;
        let fold_style = match name {
            "python" | "yaml" | "toml" => FoldStyle::Indent,
            _ => FoldStyle::Braces,
        };
        Some(Self {
            language,
            query: Arc::new(query),
            roles: Arc::new(roles),
            fold_style,
            parser,
            shared: Arc::default(),
            busy: Arc::default(),
            text: Rope::default(),
        })
    }

    #[cfg(target_family = "wasm")]
    fn parse_in_background(&self) {
        /// Leaves room for a frame at 60 Hz.
        const SLICE: Duration = Duration::from_millis(8);
        let mut parser = Parser::new();
        if parser.set_language(&self.language).is_err() {
            return;
        }
        self.busy.store(true, Ordering::Release);
        let shared = Arc::downgrade(&self.shared);
        let busy = self.busy.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let mut parsing = None;
            // Ends early when the document is closed.
            while let Some(shared) = shared.upgrade() {
                let (generation, text) = {
                    let shared = shared.lock().unwrap();
                    (shared.generation, shared.latest.clone())
                };
                // Without a reset, the parser goes on where it stopped.
                if parsing.replace(generation) != Some(generation) {
                    parser.reset();
                }
                let start = web_time::Instant::now();
                let mut progress = |_: &ParseState| {
                    if start.elapsed() < SLICE {
                        ControlFlow::Continue(())
                    } else {
                        ControlFlow::Break(())
                    }
                };
                let options = ParseOptions::new().progress_callback(&mut progress);
                if let Some(tree) = parse(&mut parser, &text, None, Some(options)) {
                    shared.lock().unwrap().tree = Some(tree);
                    break;
                }
                drop(shared);
                nerve_client::sleep(Duration::from_millis(1)).await;
            }
            busy.store(false, Ordering::Release);
        });
    }

    #[cfg(not(target_family = "wasm"))]
    fn parse_in_background(&self) {
        self.busy.store(true, Ordering::Release);
        let shared = self.shared.clone();
        let busy = self.busy.clone();
        let language = self.language.clone();
        std::thread::spawn(move || {
            let mut parser = Parser::new();
            if parser.set_language(&language).is_err() {
                busy.store(false, Ordering::Release);
                return;
            }
            loop {
                let (generation, text) = {
                    let shared = shared.lock().unwrap();
                    (shared.generation, shared.latest.clone())
                };
                let tree = parse(&mut parser, &text, None, None);
                let mut shared = shared.lock().unwrap();
                if shared.generation == generation {
                    shared.tree = tree;
                    busy.store(false, Ordering::Release);
                    return;
                }
            }
        });
    }

    fn is_busy(&self) -> bool {
        self.busy.load(Ordering::Acquire)
    }
}

fn parse(
    parser: &mut Parser,
    text: &Rope,
    old: Option<&Tree>,
    options: Option<ParseOptions>,
) -> Option<Tree> {
    let len = text.len();
    let mut read = |byte: usize, _: Point| -> &str {
        if byte >= len {
            ""
        } else {
            let (chunk, start) = text.chunk(byte);
            &chunk[byte - start..]
        }
    };
    parser.parse_with_options(&mut read, old, options)
}

impl CodeSyntax for TreeSitterSyntax {
    fn reset(&mut self, text: &Rope) {
        self.text = text.clone();
        {
            let mut shared = self.shared.lock().unwrap();
            shared.tree = None;
            shared.generation += 1;
            shared.latest = text.clone();
        }
        if self.is_busy() {
            // The running thread notices the new generation and reparses.
        } else if text.len() > SYNC_PARSE_BYTES {
            self.parse_in_background();
        } else {
            let tree = parse(&mut self.parser, text, None, None);
            self.shared.lock().unwrap().tree = tree;
        }
    }

    fn edit(&mut self, edit: TextEdit, text: &Rope) {
        self.text = text.clone();
        let mut shared = self.shared.lock().unwrap();
        shared.latest = text.clone();
        if self.is_busy() {
            shared.generation += 1;
            return;
        }
        let Some(mut tree) = shared.tree.take() else {
            drop(shared);
            self.reset(text);
            return;
        };
        let point = |(row, column)| Point { row, column };
        tree.edit(&InputEdit {
            start_byte: edit.start_byte,
            old_end_byte: edit.old_end_byte,
            new_end_byte: edit.new_end_byte,
            start_position: point(edit.start),
            old_end_position: point(edit.old_end),
            new_end_position: point(edit.new_end),
        });
        shared.tree = parse(&mut self.parser, text, Some(&tree), None);
    }

    fn busy(&self) -> Arc<AtomicBool> {
        self.busy.clone()
    }

    fn runs(&self, range: Range<usize>) -> Vec<(Range<usize>, SyntaxRole)> {
        let shared = self.shared.lock().unwrap();
        let Some(tree) = shared.tree.as_ref() else {
            return Vec::new();
        };
        if tree.root_node().end_byte() > self.text.len() + 1 {
            return Vec::new();
        }
        let mut cursor = QueryCursor::new();
        cursor.set_byte_range(range.clone());
        let text = &self.text;
        let mut captures = cursor.captures(&self.query, tree.root_node(), |node: Node| {
            text.slice(node.byte_range())
                .chunks()
                .map(str::as_bytes)
                .collect::<Vec<_>>()
                .into_iter()
        });
        // (start, end, pattern, role)
        let mut found: Vec<(usize, usize, usize, Option<SyntaxRole>)> = Vec::new();
        while let Some((m, index)) = captures.next() {
            let capture = m.captures()[*index];
            let (start, end) = (
                capture.node.start_byte().max(range.start),
                capture.node.end_byte().min(range.end),
            );
            if start < end {
                found.push((
                    start,
                    end,
                    m.pattern_index,
                    self.roles.get(capture.index as usize).copied().flatten(),
                ));
            }
        }
        flatten(found)
    }

    fn folds(&self, _text: &Rope) -> Vec<(usize, usize)> {
        self.collect_folds(None)
    }

    fn folds_for_edit(&self, range: Range<usize>, text: &Rope) -> Vec<(usize, usize)> {
        let rows = row_of(text, range.start)..=row_of(text, range.end.min(text.len()));
        self.collect_folds(Some(rows))
    }
}

impl TreeSitterSyntax {
    /// Fold ranges of multi-line block nodes, optionally only those touching
    /// `rows`. One range per start line: the outermost.
    fn collect_folds(&self, rows: Option<std::ops::RangeInclusive<usize>>) -> Vec<(usize, usize)> {
        let shared = self.shared.lock().unwrap();
        let Some(tree) = shared.tree.as_ref() else {
            return Vec::new();
        };
        let mut out: Vec<(usize, usize)> = Vec::new();
        walk_folds(tree.root_node(), self.fold_style, rows.as_ref(), &mut out);
        out.sort_unstable();
        // The outermost per start line.
        out.dedup_by(|later, first| {
            if later.0 == first.0 {
                first.1 = first.1.max(later.1);
                true
            } else {
                false
            }
        });
        out
    }
}

fn walk_folds(
    node: Node,
    style: FoldStyle,
    rows: Option<&std::ops::RangeInclusive<usize>>,
    out: &mut Vec<(usize, usize)>,
) {
    let (start, end) = (node.start_position().row, node.end_position().row);
    // Single-line nodes hold no folds; skipping them keeps a whole-document
    // walk proportional to the number of multi-line nodes.
    if start == end {
        return;
    }
    if rows.is_some_and(|r| end < *r.start() || start > *r.end()) {
        return;
    }
    if is_fold_kind(node.kind()) {
        // A block that starts on its own line (Python's `block`) folds from
        // the line that introduces it.
        let from = match node.parent() {
            Some(parent) if style == FoldStyle::Indent && node.kind() == "block" => {
                parent.start_position().row
            }
            _ => start,
        };
        let to = match style {
            FoldStyle::Braces => end,
            FoldStyle::Indent => {
                // A node ending at column 0 already stops before the next line.
                if node.end_position().column == 0 {
                    end
                } else {
                    end + 1
                }
            }
        };
        if from < to {
            out.push((from, to));
        }
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk_folds(child, style, rows, out);
    }
}

fn is_fold_kind(kind: &str) -> bool {
    matches!(
        kind,
        "block"
            | "object"
            | "array"
            | "arguments"
            | "element"
            | "object_type"
            | "table"
            | "table_array_element"
            | "literal_value"
            | "token_tree"
            | "named_imports"
            | "switch_body"
            | "class_body"
            | "match_block"
            | "block_comment"
            | "function_definition"
            | "class_definition"
            | "block_mapping_pair"
            | "block_sequence_item"
    ) || kind.ends_with("_block")
        || kind.ends_with("_body")
        || (kind.ends_with("_list") && !kind.contains("param"))
}

/// Resolves overlapping captures into ordered, non-overlapping runs: where
/// captures overlap, the one from the later query pattern wins (as in
/// `tree-sitter-highlight`), then the narrower one. Plain text has no run.
fn flatten(
    mut found: Vec<(usize, usize, usize, Option<SyntaxRole>)>,
) -> Vec<(Range<usize>, SyntaxRole)> {
    let mut cuts: Vec<usize> = found.iter().flat_map(|c| [c.0, c.1]).collect();
    cuts.sort_unstable();
    cuts.dedup();
    found.sort_by_key(|c| c.0);
    let mut upcoming = found.into_iter().peekable();
    let mut open: Vec<(usize, usize, usize, Option<SyntaxRole>)> = Vec::new();
    let mut runs: Vec<(Range<usize>, SyntaxRole)> = Vec::new();
    for pair in cuts.windows(2) {
        let (s, e) = (pair[0], pair[1]);
        open.retain(|c| c.1 > s);
        while let Some(capture) = upcoming.next_if(|c| c.0 <= s) {
            open.push(capture);
        }
        let winner = open
            .iter()
            .max_by_key(|c| (c.2, std::cmp::Reverse(c.1 - c.0)));
        let Some((_, _, _, Some(role))) = winner else {
            continue;
        };
        match runs.last_mut() {
            Some((last, last_role)) if last.end == s && last_role == role => last.end = e,
            _ => runs.push((s..e, *role)),
        }
    }
    runs
}

#[cfg(test)]
#[path = "tests/code_syntax.rs"]
mod tests;
