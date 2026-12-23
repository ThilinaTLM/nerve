//! A QR code, always dark on white so a camera reads it in every theme.

use gpui::{
    Bounds, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, canvas, div, fill, point, px, rems, size,
};
use nerve_ui::style::radius;
use qrcode::{Color, QrCode};

/// Light modules around the code, which scanners need.
const QUIET: usize = 2;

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
        .size(rems(12.))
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
