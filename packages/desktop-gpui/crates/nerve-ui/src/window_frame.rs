//! Client-side window decorations (Wayland, X11): a transparent margin that
//! holds the shadow and the resize handles, rounded corners and a hairline
//! border. The shadow is deeper while the window is active, as on GTK and
//! Electron. Server-decorated windows (macOS, Windows, Linux with server-side
//! decorations) draw their own frame, so content fills the window.

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, BoxShadow, Corners, CursorStyle, Decorations, Edges, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Pixels, ResizeEdge, Styled, Tiling, Window, div, hsla,
    point, px,
};

use crate::theme::ActiveTheme;

/// The transparent margin around a floating window: room for the shadow and
/// the resize handles.
pub const SHADOW_INSET: Pixels = px(16.);
/// The window's corner radius while floating.
pub const CORNER_RADIUS: Pixels = px(8.);
const BORDER: Pixels = px(1.);

/// Where the visible window sits inside the surface.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameGeometry {
    /// The transparent margin on each side; zero on tiled sides.
    pub inset: Edges<Pixels>,
    /// The frame's corner radii; zero where a tiled side meets the corner.
    pub radius: Corners<Pixels>,
}

impl FrameGeometry {
    /// A client-decorated window: sides tiled against the screen or another
    /// window (or all of them when maximized or fullscreen) stay square and
    /// flush.
    pub fn client(tiling: Tiling) -> Self {
        let side = |tiled: bool| if tiled { px(0.) } else { SHADOW_INSET };
        let corner = |a: bool, b: bool| if a || b { px(0.) } else { CORNER_RADIUS };
        Self {
            inset: Edges {
                top: side(tiling.top),
                right: side(tiling.right),
                bottom: side(tiling.bottom),
                left: side(tiling.left),
            },
            radius: Corners {
                top_left: corner(tiling.top, tiling.left),
                top_right: corner(tiling.top, tiling.right),
                bottom_right: corner(tiling.bottom, tiling.right),
                bottom_left: corner(tiling.bottom, tiling.left),
            },
        }
    }

    /// The window's frame, or none when the platform draws it.
    pub fn of(window: &Window) -> Self {
        match window.window_decorations() {
            Decorations::Server => Self::default(),
            Decorations::Client { tiling } => Self::client(tiling),
        }
    }

    /// Corner radii for content touching the frame, inside its border.
    pub fn content_radius(&self) -> Corners<Pixels> {
        let inner = |r: Pixels| if r > px(0.) { r - BORDER } else { r };
        Corners {
            top_left: inner(self.radius.top_left),
            top_right: inner(self.radius.top_right),
            bottom_right: inner(self.radius.bottom_right),
            bottom_left: inner(self.radius.bottom_left),
        }
    }
}

/// Rounds each corner of an element by its own radius.
pub trait CornersExt: Styled + Sized {
    fn corners(self, radii: Corners<Pixels>) -> Self {
        self.rounded_tl(radii.top_left)
            .rounded_tr(radii.top_right)
            .rounded_br(radii.bottom_right)
            .rounded_bl(radii.bottom_left)
    }
}

impl<E: Styled> CornersExt for E {}

/// Wraps the window's root content in the client-side frame when the window
/// has client-side decorations; returns it unchanged otherwise.
pub fn window_frame(content: AnyElement, window: &mut Window, cx: &App) -> AnyElement {
    let Decorations::Client { tiling } = window.window_decorations() else {
        return content;
    };
    window.set_client_inset(SHADOW_INSET);
    let geometry = FrameGeometry::client(tiling);
    window.set_client_corner_radii(geometry.radius);
    let floating = !tiling.is_tiled();
    let shadow = |alpha: f32, y: f32, blur: f32| BoxShadow {
        color: hsla(0., 0., 0., alpha),
        offset: point(px(0.), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    };
    let shadows = if window.is_window_active() {
        vec![shadow(0.5, 3., 5.), shadow(0.25, 0., 1.5)]
    } else {
        vec![shadow(0.28, 1., 3.), shadow(0.18, 0., 1.)]
    };
    let border = |tiled: bool| if tiled { px(0.) } else { BORDER };
    let resizable = window.is_resizable() && !window.is_maximized() && !window.is_fullscreen();
    div()
        .id("window-frame")
        .relative()
        .size_full()
        .pt(geometry.inset.top)
        .pr(geometry.inset.right)
        .pb(geometry.inset.bottom)
        .pl(geometry.inset.left)
        .child(
            div()
                .size_full()
                .overflow_hidden()
                .corners(geometry.radius)
                .border_color(cx.theme().colors.border.default)
                .border_t(border(tiling.top))
                .border_r(border(tiling.right))
                .border_b(border(tiling.bottom))
                .border_l(border(tiling.left))
                .when(floating, |el| el.shadow(shadows))
                .child(content),
        )
        .when(resizable, |el| el.children(resize_handles(geometry)))
        .into_any_element()
}

/// Resize handles over the transparent margin: an edge strip per floating
/// side and a corner square where two meet (reaching a little past the
/// rounded corner).
fn resize_handles(geometry: FrameGeometry) -> Vec<AnyElement> {
    let Edges {
        top,
        right,
        bottom,
        left,
    } = geometry.inset;
    let handle = |id: &'static str, edge: ResizeEdge, cursor: CursorStyle| {
        div().id(id).absolute().cursor(cursor).on_mouse_down(
            MouseButton::Left,
            move |_, window, cx| {
                cx.stop_propagation();
                window.start_window_resize(edge);
            },
        )
    };
    let corner = |a: Pixels, b: Pixels| a.max(b) + CORNER_RADIUS;
    let zero = px(0.);
    let mut handles = Vec::new();
    if top > zero {
        handles.push(
            handle("resize-top", ResizeEdge::Top, CursorStyle::ResizeUpDown)
                .top_0()
                .left_0()
                .right_0()
                .h(top),
        );
    }
    if bottom > zero {
        handles.push(
            handle(
                "resize-bottom",
                ResizeEdge::Bottom,
                CursorStyle::ResizeUpDown,
            )
            .bottom_0()
            .left_0()
            .right_0()
            .h(bottom),
        );
    }
    if left > zero {
        handles.push(
            handle(
                "resize-left",
                ResizeEdge::Left,
                CursorStyle::ResizeLeftRight,
            )
            .left_0()
            .top_0()
            .bottom_0()
            .w(left),
        );
    }
    if right > zero {
        handles.push(
            handle(
                "resize-right",
                ResizeEdge::Right,
                CursorStyle::ResizeLeftRight,
            )
            .right_0()
            .top_0()
            .bottom_0()
            .w(right),
        );
    }
    if top > zero && left > zero {
        handles.push(
            handle(
                "resize-top-left",
                ResizeEdge::TopLeft,
                CursorStyle::ResizeUpLeftDownRight,
            )
            .top_0()
            .left_0()
            .size(corner(top, left)),
        );
    }
    if top > zero && right > zero {
        handles.push(
            handle(
                "resize-top-right",
                ResizeEdge::TopRight,
                CursorStyle::ResizeUpRightDownLeft,
            )
            .top_0()
            .right_0()
            .size(corner(top, right)),
        );
    }
    if bottom > zero && left > zero {
        handles.push(
            handle(
                "resize-bottom-left",
                ResizeEdge::BottomLeft,
                CursorStyle::ResizeUpRightDownLeft,
            )
            .bottom_0()
            .left_0()
            .size(corner(bottom, left)),
        );
    }
    if bottom > zero && right > zero {
        handles.push(
            handle(
                "resize-bottom-right",
                ResizeEdge::BottomRight,
                CursorStyle::ResizeUpLeftDownRight,
            )
            .bottom_0()
            .right_0()
            .size(corner(bottom, right)),
        );
    }
    handles
        .into_iter()
        .map(IntoElement::into_any_element)
        .collect()
}

#[cfg(test)]
#[path = "tests/window_frame.rs"]
mod tests;
