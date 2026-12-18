//! Placeholder silhouettes for a result section while a call executes
//! (`ToolExecutingSkeleton.svelte`, variants from `lifecycle/core-specs.ts`).
//! Each is a sheet section itself. The web pulses its bars; here they hold
//! still, so an executing card costs no frames (its glyph already spins).

use gpui::{
    AnyElement, App, IntoElement, Length, ParentElement, Rems, RenderOnce, Styled, Window, div,
    relative, rems,
};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

/// The shape of the result a call will produce.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SkeletonVariant {
    /// Result rows (`h-5` bars).
    List { rows: usize },
    /// A code or output block (`h-3` bars, full and two-thirds width).
    Text { rows: usize },
    /// Link rows: icon, title, domain, then two lines of excerpt.
    Links { rows: usize },
    /// A picture frame reserved at `ratio` (width / height).
    Image { ratio: f32 },
}

/// One placeholder bar.
pub fn bar(width: impl Into<Length> + Clone, height: Rems, cx: &App) -> gpui::Div {
    div()
        .flex_none()
        .w(width)
        .h(height)
        .rounded(radius::SM)
        .bg(cx.theme().colors.text.default.opacity(0.10))
}

#[derive(IntoElement)]
pub struct Skeleton {
    variant: SkeletonVariant,
}

impl Skeleton {
    pub fn new(variant: SkeletonVariant) -> Self {
        Self { variant }
    }
}

impl RenderOnce for Skeleton {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let body: AnyElement = match self.variant {
            SkeletonVariant::List { rows } => v_flex()
                .children((0..rows.max(1)).map(|_| {
                    div()
                        .px_2p5()
                        .py_2()
                        .child(bar(relative(1.), rems(1.25), cx))
                }))
                .into_any_element(),
            SkeletonVariant::Text { rows } => v_flex()
                .gap_1p5()
                .px_2p5()
                .py_2()
                .children((0..rows.max(1)).map(|ix| {
                    let width = if ix % 2 == 0 { 1. } else { 2. / 3. };
                    bar(relative(width), rems(0.75), cx)
                }))
                .into_any_element(),
            SkeletonVariant::Links { rows } => v_flex()
                .children((0..rows.max(1)).map(|_| {
                    v_flex()
                        .gap_1()
                        .px_2p5()
                        .py_1p5()
                        .child(
                            h_flex()
                                .gap_2()
                                .child(bar(rems(1.), rems(0.625), cx))
                                .child(bar(relative(1.), rems(0.625), cx).flex_1())
                                .child(bar(rems(5.), rems(0.625), cx)),
                        )
                        .child(
                            v_flex()
                                .gap_1()
                                .pl_6()
                                .child(bar(relative(1.), rems(0.625), cx))
                                .child(bar(relative(0.75), rems(0.625), cx)),
                        )
                }))
                .into_any_element(),
            SkeletonVariant::Image { ratio } => div()
                .p_2()
                .child(image_frame(ratio, cx).bg(cx.theme().colors.ghost.hover))
                .into_any_element(),
        };
        div().w_full().child(body)
    }
}

/// Widest an image frame gets (`max-w-sm`).
pub const IMAGE_MAX_WIDTH: Rems = rems(24.);

/// A frame at `ratio` (width / height), as wide as the section allows up to
/// [`IMAGE_MAX_WIDTH`].
pub fn image_frame(ratio: f32, _cx: &App) -> gpui::Div {
    div()
        .w_full()
        .max_w(IMAGE_MAX_WIDTH)
        .aspect_ratio(ratio.max(0.05))
        .rounded(radius::SM)
        .overflow_hidden()
}

/// The diff section placeholder of an edit that has not streamed its text
/// yet (`DiffSections.svelte`).
pub fn diff_bars(cx: &App) -> AnyElement {
    v_flex()
        .gap_1p5()
        .py_0p5()
        .children(
            [11. / 12., 0.75, 5. / 6.]
                .into_iter()
                .map(|width| bar(relative(width), rems(0.625), cx)),
        )
        .into_any_element()
}
