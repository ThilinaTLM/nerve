//! A QR code, always dark on white so a camera reads it in every theme.

use gpui::{
    App, Bounds, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, canvas, div, fill, point, px, rems, size,
};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;
use qrcode::{Color, QrCode};

/// Light modules around the code, which scanners need.
const QUIET: usize = 2;

const SIDE: f32 = 12.;

/// Stands where a code will be, at its size: only the three corner marks.
pub fn qr_placeholder(cx: &App) -> impl IntoElement {
    let c = &cx.theme().colors;
    let ink = c.text.muted.opacity(0.25);
    let mark = || {
        div()
            .absolute()
            .size(rems(2.25))
            .p(rems(0.5))
            .border_4()
            .border_color(ink)
            .child(div().size_full().bg(ink))
    };
    let inset = rems(1.4375);
    div()
        .relative()
        .flex_none()
        .size(rems(SIDE))
        .rounded(radius::MD)
        .bg(c.surface.field)
        .child(mark().top(inset).left(inset))
        .child(mark().top(inset).right(inset))
        .child(mark().bottom(inset).left(inset))
}

/// `label` is the accessible name; the value itself is a secret and is not
/// part of it.
pub fn qr_code(value: &str, label: impl Into<SharedString>) -> impl IntoElement {
    let code = QrCode::new(value.as_bytes()).ok();
    let (width, modules) = code.map_or((0, Vec::new()), |code| (code.width(), code.to_colors()));
    div()
        .id("qr-code")
        .role(Role::Image)
        .aria_label(label.into())
        .flex_none()
        .size(rems(SIDE))
        .rounded(radius::MD)
        .overflow_hidden()
        .bg(gpui::white())
        .child(
            canvas(
                |_, _, _| {},
                move |bounds: Bounds<gpui::Pixels>, _, window, _| {
                    if width == 0 {
                        return;
                    }
                    // Whole pixels per module keep the edges sharp.
                    let side = f32::from(bounds.size.width);
                    let module = (side / (width + 2 * QUIET) as f32).floor().max(1.);
                    let inset = ((side - module * width as f32) / 2.).floor();
                    let origin = bounds.origin + point(px(inset), px(inset));
                    for (ix, _) in modules
                        .iter()
                        .enumerate()
                        .filter(|(_, color)| **color == Color::Dark)
                    {
                        let at = point(
                            px((ix % width) as f32 * module),
                            px((ix / width) as f32 * module),
                        );
                        window.paint_quad(fill(
                            Bounds::new(origin + at, size(px(module), px(module))),
                            gpui::black(),
                        ));
                    }
                },
            )
            .size_full(),
        )
}
