//! Pan and zoom of content inside a viewport (ui-kit's `pan-zoom.ts`): a
//! scale and the content's top-left offset, both in logical pixels.

pub const MIN_SCALE: f32 = 0.05;
pub const MAX_SCALE: f32 = 8.;
/// One zoom-in or zoom-out step (button, key).
pub const ZOOM_STEP: f32 = 1.25;
/// Space kept around fitted content.
pub const FIT_PADDING: f32 = 32.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub scale: f32,
    pub x: f32,
    pub y: f32,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            scale: 1.,
            x: 0.,
            y: 0.,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extent {
    pub width: f32,
    pub height: f32,
}

pub fn clamp_scale(scale: f32) -> f32 {
    if scale.is_finite() {
        scale.clamp(MIN_SCALE, MAX_SCALE)
    } else {
        1.
    }
}

/// `content` at `scale`, centred in `viewport`.
pub fn centered(viewport: Extent, content: Extent, scale: f32) -> Transform {
    Transform {
        scale,
        x: (viewport.width - content.width * scale) / 2.,
        y: (viewport.height - content.height * scale) / 2.,
    }
}

/// Centres `content` at the largest scale that fits inside the padding,
/// never above `max_scale`.
pub fn fit(viewport: Extent, content: Extent, padding: f32, max_scale: f32) -> Transform {
    let width = (viewport.width - padding * 2.).max(1.);
    let height = (viewport.height - padding * 2.).max(1.);
    let scale = clamp_scale(
        (width / content.width.max(1.))
            .min(height / content.height.max(1.))
            .min(max_scale),
    );
    centered(viewport, content, scale)
}

/// Zooms to `scale`, keeping the content point under `(px, py)` (viewport
/// coordinates) where it is.
pub fn zoom_at(current: Transform, scale: f32, px: f32, py: f32) -> Transform {
    let scale = clamp_scale(scale);
    let content_x = (px - current.x) / current.scale;
    let content_y = (py - current.y) / current.scale;
    Transform {
        scale,
        x: px - content_x * scale,
        y: py - content_y * scale,
    }
}

/// Whether `content` is larger than the `viewport`, so that there is something
/// to pan to.
pub fn overflows(view: Transform, viewport: Extent, content: Extent) -> bool {
    // Fitted content can be a rounding error larger.
    content.width * view.scale > viewport.width + 1.
        || content.height * view.scale > viewport.height + 1.
}

/// Moves `view` by `(dx, dy)`, as far as `content` still fills the `viewport`
/// up to `margin`, or stays inside it where it is smaller. A finger has no
/// other way back to content it pushed out of sight. Content that is already
/// further out can only come back.
pub fn pan_within(
    view: Transform,
    (dx, dy): (f32, f32),
    viewport: Extent,
    content: Extent,
    margin: f32,
) -> Transform {
    let along = |at: f32, by: f32, room: f32, size: f32| {
        let (low, high) = if size > room {
            (room - size - margin, margin)
        } else {
            (0., room - size)
        };
        (at + by).clamp(low.min(at), high.max(at))
    };
    let (width, height) = (content.width * view.scale, content.height * view.scale);
    Transform {
        scale: view.scale,
        x: along(view.x, dx, viewport.width, width),
        y: along(view.y, dy, viewport.height, height),
    }
}

/// The scale factor for a wheel movement of `delta_y` pixels (positive is
/// towards the user, zooming in): the web's `exp(-deltaY * 0.001)`.
pub fn wheel_factor(delta_y: f32) -> f32 {
    (delta_y * 0.001).exp()
}

#[cfg(test)]
#[path = "tests/pan_zoom.rs"]
mod tests;
