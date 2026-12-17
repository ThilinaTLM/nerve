//! Decoration of a streaming document's end: freshly revealed text fading in
//! (`ChunkFade`) and the breathing caret after the last character, as the
//! web's `StreamingTail.svelte` draws them.
//!
//! The fading ranges are source offsets, but rendered inline text has no
//! source map (Markdown marks are dropped). Fresh text is always at the end
//! of the revealed source, so the ranges are aligned from the end: a range
//! `n` bytes before the end of the source covers the last `n` bytes of the
//! document's last text. Marks inside a fresh chunk (`**`) shift it by their
//! length, which a 220 ms fade does not show.

use std::ops::Range;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, Size, TextLayout, TextRun, Window, point,
    px, size,
};
use nerve_ui::motion::{Caret, FadeSegment};

use super::parse::{Block, BlockKind};

/// What a streaming document draws at its end.
#[derive(Clone, Debug, Default)]
pub struct StreamDecor {
    /// Fading source ranges and their opacity (`ChunkFade::segments`).
    pub fades: Vec<FadeSegment>,
    /// Draw the caret after the last character.
    pub caret: bool,
    /// The end of the source without trailing whitespace; set by
    /// `MarkdownDoc::render_streaming`.
    pub(super) source_end: usize,
}

impl StreamDecor {
    pub fn new(fades: Vec<FadeSegment>, caret: bool) -> Self {
        Self {
            fades,
            caret,
            source_end: 0,
        }
    }

    /// `(range, alpha)` in a text of `len` bytes that ends where the source
    /// ends.
    pub(super) fn text_fades(&self, text: &str) -> Vec<(Range<usize>, f32)> {
        let len = text.len();
        self.fades
            .iter()
            .filter_map(|fade| {
                let from_end = |offset: usize| self.source_end.saturating_sub(offset);
                let start = floor_boundary(text, len.saturating_sub(from_end(fade.range.start)));
                let end = floor_boundary(text, len.saturating_sub(from_end(fade.range.end)));
                (end > start).then_some((start..end, fade.alpha))
            })
            .collect()
    }
}

fn floor_boundary(text: &str, mut ix: usize) -> usize {
    ix = ix.min(text.len());
    while !text.is_char_boundary(ix) {
        ix -= 1;
    }
    ix
}

/// The block whose text ends the document, following the last list item and
/// quote down; `None` when the document ends in something that is not text
/// (code, a table, a rule), where the caret goes on its own line.
pub(super) fn last_text_block<'a>(blocks: &[&'a Block]) -> Option<&'a Block> {
    let mut block = *blocks.last()?;
    loop {
        match &block.kind {
            BlockKind::Paragraph(_) | BlockKind::Heading(..) => return Some(block),
            BlockKind::Quote(children) => block = children.last()?,
            BlockKind::List { items, .. } => block = items.last()?.blocks.last()?,
            _ => return None,
        }
    }
}

/// `runs` with each `(range, alpha)` drawn at that opacity; runs are split
/// at the range edges.
pub(super) fn fade_runs(runs: Vec<TextRun>, fades: &[(Range<usize>, f32)]) -> Vec<TextRun> {
    if fades.is_empty() {
        return runs;
    }
    let alpha_at = |ix: usize| {
        fades
            .iter()
            .find(|(range, _)| range.contains(&ix))
            .map_or(1., |(_, alpha)| *alpha)
    };
    let mut cuts: Vec<usize> = fades.iter().flat_map(|(r, _)| [r.start, r.end]).collect();
    cuts.sort_unstable();
    let mut out = Vec::with_capacity(runs.len() + 2 * fades.len());
    let mut at = 0;
    for run in runs {
        let end = at + run.len;
        let mut start = at;
        for &cut in cuts.iter().filter(|&&c| c > at && c < end) {
            out.push(faded(&run, cut - start, alpha_at(start)));
            start = cut;
        }
        out.push(faded(&run, end - start, alpha_at(start)));
        at = end;
    }
    out
}

fn faded(run: &TextRun, len: usize, alpha: f32) -> TextRun {
    let mut run = run.clone();
    run.len = len;
    if alpha < 1. {
        run.color.a *= alpha;
        if let Some(background) = &mut run.background_color {
            background.a *= alpha;
        }
        if let Some(underline) = &mut run.underline
            && let Some(color) = &mut underline.color
        {
            color.a *= alpha;
        }
    }
    run
}

/// Space between the last character and the caret (`margin-left: 0.3em`).
const CARET_GAP_EM: f32 = 0.3;

/// Text followed by the caret, placed after its last character once the
/// text is laid out (GPUI cannot flow an element inline with text).
pub(super) struct TrailingCaret {
    pub child: AnyElement,
    pub layout: TextLayout,
    pub caret: AnyElement,
}

impl Element for TrailingCaret {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.prepaint(window, cx);
        let end = self.layout.len();
        let Some(at) = self.layout.position_for_index(end) else {
            return;
        };
        let line = self.layout.line_height();
        let space: Size<AvailableSpace> = size(
            AvailableSpace::Definite(line),
            AvailableSpace::Definite(line),
        );
        let caret = self.caret.layout_as_root(space, window, cx);
        let font_size = window.text_style().font_size.to_pixels(window.rem_size());
        let gap = if end == 0 {
            px(0.)
        } else {
            font_size * CARET_GAP_EM
        };
        let origin = point(at.x + gap, at.y + (line - caret.height) / 2.);
        self.caret.prepaint_at(origin, window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
        self.caret.paint(window, cx);
    }
}

/// The caret as an element.
pub(super) fn caret() -> AnyElement {
    Caret::new().into_any_element()
}

#[cfg(test)]
#[path = "tests/decor.rs"]
mod tests;
