use std::f32::consts::{FRAC_PI_2, TAU};

use gpui::{
    App, Bounds, Hsla, IntoElement, PathBuilder, Pixels, Point, RenderOnce, Styled, Window, canvas,
    point, rems,
};

use crate::theme::ActiveTheme;

/// A small pie ring for a fraction (context usage), as the web's
/// `ProgressRing`: a track in the border colour, the filled share clockwise
/// from the top in `color`, and a hole in the surface colour `hole`.
#[derive(IntoElement)]
pub struct ProgressRing {
    fraction: f32,
    color: Option<Hsla>,
    hole: Option<Hsla>,
}

impl ProgressRing {
    pub fn new(fraction: f32) -> Self {
        Self {
            fraction: fraction.clamp(0., 1.),
            color: None,
            hole: None,
        }
    }

    /// The fill colour (default muted text).
    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }

    /// The colour of the surface behind the ring (default `surface.card`).
    pub fn hole(mut self, hole: Hsla) -> Self {
        self.hole = Some(hole);
        self
    }
}

/// Points on a circle from angle `from` to `to` (radians, clockwise from
/// the top).
fn arc(center: Point<Pixels>, radius: Pixels, from: f32, to: f32) -> Vec<Point<Pixels>> {
    let steps = ((to - from).abs() / TAU * 48.).ceil().max(2.) as usize;
    (0..=steps)
        .map(|i| {
            let angle = from + (to - from) * i as f32 / steps as f32 - FRAC_PI_2;
            point(
                center.x + radius * angle.cos(),
                center.y + radius * angle.sin(),
            )
        })
        .collect()
}

fn fill(points: &[Point<Pixels>], color: Hsla, window: &mut Window) {
    let mut path = PathBuilder::fill();
    path.add_polygon(points, true);
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

impl RenderOnce for ProgressRing {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = &cx.theme().colors;
        let track = c.border.default.opacity(0.82);
        let color = self.color.unwrap_or(c.text.muted);
        let hole = self.hole.unwrap_or(c.surface.card);
        let fraction = self.fraction;
        canvas(
            |_, _, _| {},
            move |bounds: Bounds<Pixels>, _, window, _| {
                let center = bounds.center();
                let radius = bounds.size.width.min(bounds.size.height) / 2.;
                fill(&arc(center, radius, 0., TAU), track, window);
                if fraction > 0. {
                    let mut sector = vec![center];
                    sector.extend(arc(center, radius, 0., TAU * fraction));
                    fill(&sector, color, window);
                }
                fill(&arc(center, radius * (8. / 12.), 0., TAU), hole, window);
            },
        )
        .flex_none()
        .size(rems(0.75))
    }
}
