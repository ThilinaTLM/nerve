//! Files a quick_script run, an extension tool or a python_exec call wrote
//! (`ArtifactList.svelte`): PNG and JPEG previews with a caption, other
//! files as `handle · size` rows. Every entry opens its file.
//!
//! The web plays video and audio artifacts inline; the native client has no
//! media player yet, so those list as file rows that open in the system app.

use std::path::PathBuf;

use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, StyledImage, div, img,
    prelude::FluentBuilder, rems,
};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use super::card::OpenTarget;
use super::presentation::chips::format_byte_size;
use super::presentation::view::Artifact;

/// Largest preview box (`ImageFrame`'s `max-h-60 max-w-80`).
const MAX_HEIGHT: gpui::Rems = rems(15.);
const MAX_WIDTH: gpui::Rems = rems(20.);

const OPEN_LABEL: &str = "Open artifact in a file tab";

fn previewable(media_type: &str) -> bool {
    matches!(media_type, "image/png" | "image/jpeg")
}

/// Width over height of a preview, 4:3 when the artifact has no size.
fn ratio(artifact: &Artifact) -> f32 {
    match (artifact.width, artifact.height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => w as f32 / h as f32,
        _ => 4. / 3.,
    }
}

/// The frame of a preview that could not load (`ToolImage`'s failure).
fn unavailable(muted: gpui::Hsla, well: gpui::Hsla) -> AnyElement {
    h_flex()
        .gap_2()
        .min_h(rems(6.))
        .w(MAX_WIDTH)
        .justify_center()
        .p_4()
        .rounded(radius::SM)
        .bg(well)
        .text_role(TextRole::Ui)
        .text_color(muted)
        .child(Icon::new(IconName::ImageOff).size(IconSize::Large))
        .child(div().child("Image unavailable"))
        .into_any_element()
}

/// `handle · size`.
fn caption_text(artifact: &Artifact) -> String {
    format!(
        "{} · {}",
        artifact.handle,
        format_byte_size(artifact.bytes as f64)
    )
}

fn open(artifact: &Artifact) -> OpenTarget {
    OpenTarget::Path {
        path: artifact.path.clone(),
        line: None,
    }
}

/// An artifact handle that opens its file, inline in text (call summaries,
/// the `Files` line).
pub fn link(id: ElementId, artifact: &Artifact, cx: &App) -> AnyElement {
    let c = &cx.theme().colors;
    let hover = c.text.default;
    let target = open(artifact);
    div()
        .id(id)
        .role(gpui::Role::Link)
        .aria_label(SharedString::from(format!("Open {}", artifact.handle)))
        .flex_none()
        .cursor_pointer()
        .font_mono()
        .text_color(c.text.accent)
        .hover(move |st| st.text_color(hover))
        .on_click(move |_, _, cx| target.open(cx))
        .child(artifact.handle.clone())
        .into_any_element()
}

/// One sheet section listing `artifacts`.
pub fn list(id: &str, artifacts: &[&Artifact], cx: &App) -> AnyElement {
    let c = cx.theme().colors.clone();
    let rows = artifacts.iter().enumerate().map(|(ix, artifact)| {
        let key = |part: &str| ElementId::Name(format!("{id}:artifact:{ix}:{part}").into());
        let target = open(artifact);
        if previewable(&artifact.media_type) {
            let hover = c.text.default;
            let (muted, well, muted_well) = (c.text.muted, c.surface.well, c.ghost.hover);
            v_flex()
                .gap_1p5()
                .p_2()
                .child(
                    div()
                        .id(key("preview"))
                        .role(gpui::Role::Image)
                        .aria_label(SharedString::from(artifact.handle.clone()))
                        .cursor_pointer()
                        .on_click({
                            let target = target.clone();
                            move |_, _, cx| target.open(cx)
                        })
                        .child(
                            img(PathBuf::from(&artifact.path))
                                .max_h(MAX_HEIGHT)
                                .max_w(MAX_WIDTH)
                                .rounded(radius::SM)
                                .object_fit(ObjectFit::Contain)
                                .with_loading({
                                    let ratio = ratio(artifact);
                                    move || {
                                        div()
                                            .w(MAX_WIDTH)
                                            .aspect_ratio(ratio)
                                            .rounded(radius::SM)
                                            .bg(muted_well)
                                            .into_any_element()
                                    }
                                })
                                .with_fallback(move || unavailable(muted, well)),
                        ),
                )
                .child(
                    div()
                        .id(key("caption"))
                        .role(gpui::Role::Button)
                        .aria_label(OPEN_LABEL)
                        .cursor_pointer()
                        .truncate()
                        .font_mono()
                        .text_role(TextRole::Ui)
                        .text_color(c.text.muted)
                        .hover(move |st| st.text_color(hover))
                        .on_click(move |_, _, cx| target.open(cx))
                        .child(caption_text(artifact)),
                )
                .into_any_element()
        } else {
            let hover = c.text.default;
            h_flex()
                .id(key("row"))
                .role(gpui::Role::Button)
                .aria_label(SharedString::from(format!(
                    "{OPEN_LABEL}: {}",
                    artifact.handle
                )))
                .w_full()
                .min_w_0()
                .items_baseline()
                .gap_2()
                .px_2p5()
                .py_0p5()
                .cursor_pointer()
                .text_role(TextRole::Ui)
                .text_color(c.text.muted)
                .hover(move |st| st.text_color(hover))
                .on_click(move |_, _, cx| target.open(cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_mono()
                        .child(artifact.handle.clone()),
                )
                .child(
                    div()
                        .flex_none()
                        .text_role(TextRole::Caption)
                        .child(format_byte_size(artifact.bytes as f64)),
                )
                .into_any_element()
        }
    });
    v_flex()
        .id(ElementId::Name(format!("{id}:artifacts").into()))
        .role(gpui::Role::List)
        .aria_label("Artifacts")
        .w_full()
        .min_w_0()
        .py_1()
        .when(artifacts.is_empty(), |el| el.hidden())
        .children(rows)
        .into_any_element()
}
