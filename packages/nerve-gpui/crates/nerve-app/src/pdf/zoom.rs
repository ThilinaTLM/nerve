//! Zoom and DPI-bucket arithmetic of the PDF view. Pure, so it is unit
//! tested without a window.
//!
//! Zoom 1.0 shows a page at 96 DPI (a 612 × 792 pt Letter page is 816 × 1056
//! logical pixels). Bitmaps are rendered at a *bucket*, the smallest rung of
//! [`BUCKETS`] that is at least the zoom, times the window's scale factor, so
//! zooming within a rung reuses the cached bitmap and the GPU scales it.

/// Logical pixels per PDF point at zoom 1.0 (96 DPI over 72 points per inch).
pub const PX_PER_POINT: f32 = 96.0 / 72.0;

/// Render scales relative to zoom 1.0 ("×1, ×1.5, ×2, …").
pub const BUCKETS: [f32; 7] = [0.25, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0];

pub const MIN_ZOOM: f32 = 0.1;
pub const MAX_ZOOM: f32 = 5.0;

/// Zoom steps of the zoom in/out buttons and Ctrl +/−.
const STEPS: [f32; 17] = [
    0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0, 5.0,
];

/// Largest bitmap side and area (pixels) a page is rendered at. Pages above
/// it render at a lower scale and the GPU stretches them.
const MAX_SIDE: f32 = 16_000.0;
const MAX_AREA: f32 = 40_000_000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ZoomMode {
    FitWidth,
    FitPage,
    Custom(f32),
}

/// The bucket (index into [`BUCKETS`]) a zoom renders at.
pub fn bucket_for(zoom: f32) -> usize {
    BUCKETS
        .iter()
        .position(|b| *b >= zoom - 1e-3)
        .unwrap_or(BUCKETS.len() - 1)
}

/// Bitmap pixels per PDF point for a bucket on a display with `window_scale`,
/// reduced so a `width_pt` × `height_pt` page stays within the size limits.
pub fn render_scale(bucket: usize, window_scale: f32, width_pt: f32, height_pt: f32) -> f32 {
    let wanted = BUCKETS[bucket.min(BUCKETS.len() - 1)] * window_scale * PX_PER_POINT;
    let (w, h) = (width_pt.max(1.0), height_pt.max(1.0));
    let by_side = MAX_SIDE / w.max(h);
    let by_area = (MAX_AREA / (w * h)).sqrt();
    wanted.min(by_side).min(by_area)
}

/// The zoom that fits the widest page to the viewport width (`FitWidth`) or
/// the largest page entirely in the viewport (`FitPage`); `Custom` is
/// returned as is. `margin` is the space kept free on every side.
pub fn resolve(
    mode: ZoomMode,
    viewport: (f32, f32),
    largest_page_pt: (f32, f32),
    margin: f32,
) -> f32 {
    let by_width = (viewport.0 - 2.0 * margin) / (largest_page_pt.0.max(1.0) * PX_PER_POINT);
    let by_height = (viewport.1 - 2.0 * margin) / (largest_page_pt.1.max(1.0) * PX_PER_POINT);
    let zoom = match mode {
        ZoomMode::FitWidth => by_width,
        ZoomMode::FitPage => by_width.min(by_height),
        ZoomMode::Custom(z) => z,
    };
    if zoom.is_finite() {
        zoom.clamp(MIN_ZOOM, MAX_ZOOM)
    } else {
        1.0
    }
}

/// The next rung above (`up`) or below the zoom.
pub fn step(zoom: f32, up: bool) -> f32 {
    let next = if up {
        STEPS.iter().find(|s| **s > zoom + 1e-3)
    } else {
        STEPS.iter().rev().find(|s| **s < zoom - 1e-3)
    };
    *next.unwrap_or(if up { &MAX_ZOOM } else { &MIN_ZOOM })
}

#[cfg(test)]
#[path = "tests/zoom.rs"]
mod tests;
