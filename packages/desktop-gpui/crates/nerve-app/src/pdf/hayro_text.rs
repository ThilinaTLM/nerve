//! Text extraction on `hayro`: a [`Device`] that keeps the glyph runs
//! `interpret_page` reports (fill, stroke, invisible OCR text and annotation
//! appearances alike) and ignores everything else, placed with the same
//! page transform as [`hayro::render`] so the boxes line up with the bitmap.

use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::{BfString, WritingMode};
use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image, ImageDrawProps,
    InterpreterCache, InterpreterSettings, SoftMask, interpret_page,
};
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::{Affine, BezPath, Point, Rect};

use super::text::{self, PageText, RawGlyph};

/// Glyph space units per em (`hayro_font::UNITS_PER_EM`).
const UNITS_PER_EM: f64 = 1000.0;
/// The em box drawn around a glyph, in glyph units: typical ascender and
/// descender, so highlights cover accents and descenders.
const ASCENT: f64 = 880.0;
const DESCENT: f64 = -220.0;
/// Fallback advance (half an em) when a font has no width for a glyph.
const DEFAULT_ADVANCE: f64 = 500.0;

struct Capture {
    glyphs: Vec<RawGlyph>,
    page: Rect,
}

impl<'a> Device<'a> for Capture {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}

    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        let vertical = matches!(run.writing_mode(), WritingMode::Vertical);
        for glyph in run.glyphs() {
            // Unmapped glyphs stay as placeholders with no text.
            let text = match glyph.as_unicode() {
                Some(BfString::Char(c)) => c.to_string(),
                Some(BfString::String(s)) => s,
                None => String::new(),
            };
            let transform = props.transform * glyph.transform();
            if let Some(raw) = place(text, transform, advance(glyph), vertical, self.page) {
                self.glyphs.push(raw);
            }
        }
    }
}

fn advance(glyph: &Glyph<'_>) -> f64 {
    let width = match glyph {
        Glyph::Outline(g) => g.advance_width(),
        Glyph::Type3(g) => g.advance_width(),
    };
    width
        .filter(|w| w.is_finite() && *w > 0.0)
        .map_or(DEFAULT_ADVANCE, f64::from)
}

/// The glyph's box and direction in page points; `None` when it lies
/// outside the page (cropped away) or is degenerate.
fn place(
    text: String,
    transform: Affine,
    advance: f64,
    vertical: bool,
    page: Rect,
) -> Option<RawGlyph> {
    let [a, b, c, d, _, _] = transform.as_coeffs();
    let size = ((a * d - b * c).abs().sqrt() * UNITS_PER_EM) as f32;
    // Vertical fonts' widths are horizontal; their glyphs fill an em.
    let advance = if vertical { UNITS_PER_EM } else { advance };
    let corners = [
        Point::new(0.0, DESCENT),
        Point::new(advance, DESCENT),
        Point::new(advance, ASCENT),
        Point::new(0.0, ASCENT),
    ]
    .map(|p| transform * p);
    let centre = Point::new(
        (corners[0].x + corners[2].x) / 2.0,
        (corners[0].y + corners[2].y) / 2.0,
    );
    if !page.contains(centre) {
        return None;
    }
    // Lines run along the glyph's x axis, or down its y axis when vertical
    // (page space has y down, so glyph-space "down" is -y).
    let axis = if vertical {
        transform * Point::new(0.0, -1.0) - transform * Point::ZERO
    } else {
        transform * Point::new(1.0, 0.0) - transform * Point::ZERO
    };
    let length = axis.hypot();
    if !(length.is_finite() && length > 0.0 && size.is_finite() && size > 0.0) {
        return None;
    }
    Some(RawGlyph {
        text,
        quad: corners.map(|p| (p.x as f32, p.y as f32)),
        dir: ((axis.x / length) as f32, (axis.y / length) as f32),
        size,
    })
}

/// The text of `page`, laid out in reading order.
pub fn extract<'a>(
    page: &Page<'a>,
    cache: &InterpreterCache<'a>,
    settings: &InterpreterSettings,
) -> PageText {
    let (width, height) = page.render_dimensions();
    let bounds = Rect::new(0.0, 0.0, width as f64, height as f64);
    let mut context = Context::new(
        page.initial_transform(true).to_kurbo(),
        bounds,
        cache,
        page.xref(),
        settings.clone(),
    );
    let mut capture = Capture {
        glyphs: Vec::new(),
        page: bounds,
    };
    interpret_page(page, &mut context, &mut capture);
    text::layout(&capture.glyphs)
}
