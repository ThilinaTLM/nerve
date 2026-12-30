//! Images in tool results (`ToolImage` / `ImageFrame`): fetched once per
//! asset from the daemon (`/api/assets/{id}`) on a background thread and kept
//! for the session. A skeleton frame holds the place while it loads; a
//! failed fetch shows "Image unavailable".

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    App, AppContext, Global, Image, ImageFormat, IntoElement, ObjectFit, ParentElement, RenderOnce,
    Styled, StyledImage, Window, div, img, rems,
};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use super::skeleton::image_frame;
use crate::hub::DaemonAccess;
use crate::svg_files::without_files;

/// Largest image box in a card (`max-h-60 max-w-80`).
const MAX_HEIGHT: gpui::Rems = rems(15.);
const MAX_WIDTH: gpui::Rems = rems(20.);

#[derive(Clone)]
enum Asset {
    Loading,
    Ready(Arc<Image>),
    Failed,
}

#[derive(Default)]
struct Assets(HashMap<String, Asset>);

impl Global for Assets {}

fn format_for(mime: &str) -> Option<ImageFormat> {
    Some(match mime.split(';').next()?.trim() {
        "image/png" => ImageFormat::Png,
        "image/jpeg" | "image/jpg" => ImageFormat::Jpeg,
        "image/gif" => ImageFormat::Gif,
        "image/webp" => ImageFormat::Webp,
        "image/svg+xml" => ImageFormat::Svg,
        "image/bmp" => ImageFormat::Bmp,
        "image/tiff" => ImageFormat::Tiff,
        _ => return None,
    })
}

/// The asset's state, starting its fetch on first use.
fn asset(id: &str, cx: &mut App) -> Asset {
    if let Some(asset) = cx.default_global::<Assets>().0.get(id) {
        return asset.clone();
    }
    let Some(access) = cx.try_global::<DaemonAccess>().cloned() else {
        return Asset::Failed;
    };
    cx.default_global::<Assets>()
        .0
        .insert(id.to_string(), Asset::Loading);
    let id = id.to_string();
    let target = access.target.clone();
    let fetch_id = id.clone();
    let task =
        cx.background_spawn(async move { nerve_client::get_asset(&target, &fetch_id).await });
    cx.spawn(async move |cx| {
        let result: anyhow::Result<(Vec<u8>, String)> = task.await;
        let asset = match result {
            Ok((bytes, mime)) => match format_for(mime.as_str()) {
                Some(format) => {
                    let bytes = match format {
                        ImageFormat::Svg => without_files(&bytes).into_owned(),
                        _ => bytes,
                    };
                    Asset::Ready(Arc::new(Image::from_bytes(format, bytes)))
                }
                None => Asset::Failed,
            },
            Err(_) => Asset::Failed,
        };
        cx.update(|cx| {
            cx.default_global::<Assets>().0.insert(id, asset);
            cx.refresh_windows();
        });
    })
    .detach();
    Asset::Loading
}

#[derive(IntoElement)]
pub struct ResultImage {
    asset_id: String,
}

impl ResultImage {
    pub fn new(asset_id: impl Into<String>) -> Self {
        Self {
            asset_id: asset_id.into(),
        }
    }
}

impl RenderOnce for ResultImage {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        match asset(&self.asset_id, cx) {
            Asset::Ready(image) => img(image)
                .max_h(MAX_HEIGHT)
                .max_w(MAX_WIDTH)
                .rounded(radius::SM)
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            Asset::Loading => image_frame(1., cx)
                .max_w(MAX_WIDTH)
                .bg(c.ghost.hover)
                .into_any_element(),
            Asset::Failed => h_flex()
                .gap_2()
                .min_h(rems(6.))
                .justify_center()
                .p_4()
                .rounded(radius::SM)
                .bg(c.surface.well)
                .text_role(TextRole::Ui)
                .text_color(c.text.muted)
                .child(Icon::new(IconName::ImageOff).size(IconSize::Large))
                .child(div().child("Image unavailable"))
                .into_any_element(),
        }
    }
}
