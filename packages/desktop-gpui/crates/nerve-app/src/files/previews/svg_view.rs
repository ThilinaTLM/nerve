//! An SVG file in the pan and zoom view. gpui's `svg()` paints a monochrome
//! icon mask, so the SVG is rasterised by resvg (through gpui's
//! `SvgRenderer`) at the zoom's scale and shown with `img()`, like the
//! Mermaid diagrams. The draft is re-parsed after a short pause; while it is
//! invalid, the last good picture stays and a notice shows the error.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, AppContext as _, ClipboardItem, Context, ElementId, ImageSource, IntoElement, ObjectFit,
    ParsedSvg, Render, RenderImage, SharedString, Styled as _, StyledImage as _, Task, Window, img,
};
use nerve_ui::components::FloatingNotice;
use nerve_ui::media::ZoomableMedia;

use super::chrome::Chrome;
use super::common;
use super::decode::svg_renderer;

const DEBOUNCE: Duration = Duration::from_millis(150);
/// gpui caps a raster's side at this many pixels.
const MAX_RASTER_SIDE: f32 = 8192.;
/// Rasters kept (the zoom levels last shown).
const MAX_RASTERS: usize = 3;

/// A parsed SVG and what is known of its size.
struct Parsed {
    tree: Arc<ParsedSvg>,
    /// The size it is drawn at (the root `width` and `height`, else its
    /// `viewBox`), in pixels.
    width: f32,
    height: f32,
    /// `W×H` of the root `viewBox` (else the drawn size), for the readout.
    readout: String,
}

/// Rasters of the current picture, by scale.
#[derive(Default)]
struct Rasters {
    generation: u64,
    parsed: Option<Rc<Parsed>>,
    /// `(scale bits, raster or pending, last use)`.
    entries: Vec<(u32, Option<Arc<RenderImage>>, u64)>,
    clock: u64,
}

impl Rasters {
    /// The raster to draw at `scale` device pixels per unit: the exact one
    /// when ready, else the closest ready one. Starts the exact raster once
    /// `settled` (or when nothing is ready yet).
    fn image(
        this: &Rc<RefCell<Self>>,
        scale: f32,
        settled: bool,
        cx: &mut App,
    ) -> Option<Arc<RenderImage>> {
        let mut r = this.borrow_mut();
        let parsed = r.parsed.clone()?;
        let max = MAX_RASTER_SIDE / parsed.width.max(parsed.height).max(1.);
        let scale = scale.clamp(0.01, max.max(0.01));
        let key = scale.to_bits();
        r.clock += 1;
        let clock = r.clock;
        let mut exact = None;
        let mut pending = false;
        for (k, raster, used) in &mut r.entries {
            if *k == key {
                *used = clock;
                match raster {
                    Some(image) => exact = Some(image.clone()),
                    None => pending = true,
                }
            }
        }
        if exact.is_some() {
            return exact;
        }
        let stand_in = r
            .entries
            .iter()
            .filter_map(|(k, raster, _)| {
                let ratio = (f32::from_bits(*k) / scale).ln();
                raster
                    .as_ref()
                    .map(|image| (ratio.abs() - if ratio > 0. { 0.01 } else { 0. }, image))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, image)| image.clone());
        let nothing_coming =
            stand_in.is_none() && !r.entries.iter().any(|(_, raster, _)| raster.is_none());
        if !pending && (settled || nothing_coming) {
            r.entries.push((key, None, clock));
            let generation = r.generation;
            drop(r);
            Self::rasterize(this.clone(), parsed, generation, key, scale, cx);
        }
        stand_in
    }

    fn rasterize(
        this: Rc<RefCell<Self>>,
        parsed: Rc<Parsed>,
        generation: u64,
        key: u32,
        scale: f32,
        cx: &mut App,
    ) {
        let renderer = svg_renderer();
        let tree = parsed.tree.clone();
        // `render_parsed` draws at twice the scale it is given.
        let task = cx.background_spawn(async move { renderer.render_parsed(&tree, scale / 2.) });
        cx.spawn(async move |cx| {
            let result = task.await;
            cx.update(|cx| {
                let mut r = this.borrow_mut();
                if r.generation != generation {
                    return;
                }
                match result {
                    Ok(image) => {
                        if let Some(entry) = r.entries.iter_mut().find(|(k, ..)| *k == key) {
                            entry.1 = Some(image);
                        }
                    }
                    Err(error) => {
                        log::debug!("svg raster failed: {error}");
                        r.entries.retain(|(k, ..)| *k != key);
                    }
                }
                while r.entries.iter().filter(|(_, i, _)| i.is_some()).count() > MAX_RASTERS {
                    let Some(oldest) = r
                        .entries
                        .iter()
                        .enumerate()
                        .filter(|(_, (_, i, _))| i.is_some())
                        .min_by_key(|(_, (_, _, used))| *used)
                        .map(|(ix, _)| ix)
                    else {
                        break;
                    };
                    if let (_, Some(image), _) = r.entries.remove(oldest) {
                        cx.drop_image(image, None);
                    }
                }
                cx.refresh_windows();
            });
        })
        .detach();
    }

    fn replace(&mut self, parsed: Rc<Parsed>, cx: &mut App) {
        self.generation += 1;
        self.parsed = Some(parsed);
        for (_, raster, _) in self.entries.drain(..) {
            if let Some(image) = raster {
                cx.drop_image(image, None);
            }
        }
    }
}

pub struct SvgFileView {
    id: ElementId,
    /// The latest draft, shown after [`DEBOUNCE`].
    text: SharedString,
    error: Option<SharedString>,
    rasters: Rc<RefCell<Rasters>>,
    chrome: Chrome,
    pending: Option<Task<()>>,
}

impl SvgFileView {
    pub fn new(bytes: &[u8], cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            id: ElementId::NamedInteger("svg-view".into(), cx.entity_id().as_u64()),
            text: SharedString::default(),
            error: None,
            rasters: Rc::default(),
            chrome: Chrome::default(),
            pending: None,
        };
        view.show(bytes, cx);
        view
    }

    pub fn set_chrome(&mut self, chrome: Chrome, cx: &mut Context<Self>) {
        self.chrome = chrome;
        cx.notify();
    }

    /// Shows the draft `bytes` after a short pause, so typing does not
    /// render on every key.
    pub fn set_bytes(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        let text: SharedString = String::from_utf8_lossy(bytes).into_owned().into();
        if text == self.text {
            return;
        }
        self.pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            this.update(cx, |this, cx| {
                this.pending = None;
                this.show(text.as_bytes(), cx);
            })
            .ok();
        }));
    }

    fn show(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        self.text = String::from_utf8_lossy(bytes).into_owned().into();
        let text = self.text.clone();
        let task = cx.background_spawn(async move { parse(&text) });
        self.pending = Some(cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.pending = None;
                match result {
                    Ok(parsed) => {
                        this.error = None;
                        this.rasters.borrow_mut().replace(Rc::new(parsed), cx);
                    }
                    Err(error) => this.error = Some(error.into()),
                }
                cx.notify();
            })
            .ok();
        }));
    }
}

fn parse(text: &str) -> Result<Parsed, String> {
    let size = svg_size(text).ok_or("the SVG has no width, height or viewBox")?;
    let tree = svg_renderer()
        .parse_svg(text.as_bytes())
        .map_err(|error| summary(&error.to_string()))?;
    Ok(Parsed {
        tree: Arc::new(tree),
        width: size.width,
        height: size.height,
        readout: format!("{}×{}", number(size.view_width), number(size.view_height)),
    })
}

fn summary(error: &str) -> String {
    error.lines().next().unwrap_or("").trim().to_string()
}

/// `640` and `12.5`, not `640.0`.
fn number(value: f32) -> String {
    let rounded = (value * 100.).round() / 100.;
    format!("{rounded}")
}

#[derive(Debug, PartialEq)]
struct SvgSize {
    width: f32,
    height: f32,
    view_width: f32,
    view_height: f32,
}

/// The size of the root `<svg>`: `width` and `height` when absolute, else
/// the `viewBox`; the readout shows the `viewBox` size when there is one.
fn svg_size(text: &str) -> Option<SvgSize> {
    let start = text.find("<svg")?;
    let tag = &text[start..start + text[start..].find('>')?];
    let attribute = |name: &str| -> Option<&str> {
        let mut from = 0;
        while let Some(found) = tag[from..].find(name) {
            let at = from + found;
            from = at + name.len();
            let before = tag[..at].chars().next_back();
            if !before.is_some_and(char::is_whitespace) {
                continue;
            }
            let rest = tag[from..].trim_start().strip_prefix('=')?.trim_start();
            let quote = rest.chars().next().filter(|q| *q == '"' || *q == '\'')?;
            let value = &rest[1..];
            return Some(&value[..value.find(quote)?]);
        }
        None
    };
    let view_box = attribute("viewBox").and_then(|value| {
        let numbers: Vec<f32> = value
            .split(|c: char| c.is_whitespace() || c == ',')
            .filter(|p| !p.is_empty())
            .filter_map(|p| p.parse().ok())
            .collect();
        match numbers[..] {
            [_, _, w, h] if w > 0. && h > 0. => Some((w, h)),
            _ => None,
        }
    });
    let width = attribute("width").and_then(length);
    let height = attribute("height").and_then(length);
    let (width, height) = match (width, height, view_box) {
        (Some(w), Some(h), _) => (w, h),
        (Some(w), None, Some((vw, vh))) => (w, w * vh / vw),
        (None, Some(h), Some((vw, vh))) => (h * vw / vh, h),
        (None, None, Some((w, h))) => (w, h),
        _ => return None,
    };
    let (view_width, view_height) = view_box.unwrap_or((width, height));
    Some(SvgSize {
        width,
        height,
        view_width,
        view_height,
    })
}

/// An absolute CSS length in pixels; `None` for percentages and font units.
fn length(value: &str) -> Option<f32> {
    let value = value.trim();
    let split = value
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+'))
        .unwrap_or(value.len());
    let number: f32 = value[..split].parse().ok()?;
    let factor = match value[split..].trim() {
        "" | "px" => 1.,
        "pt" => 4. / 3.,
        "pc" => 16.,
        "mm" => 96. / 25.4,
        "cm" => 96. / 2.54,
        "in" => 96.,
        _ => return None,
    };
    (number > 0.).then_some(number * factor)
}

impl Render for SvgFileView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut media = ZoomableMedia::new(self.id.clone(), "SVG image")
            .wheel_zoom(true)
            .transparency_toggle();
        if let Some(item) = common::slot(&self.chrome.top_start, window, cx) {
            media = media.top_start(item);
        }
        if let Some(item) = common::slot(&self.chrome.top_end, window, cx) {
            media = media.top_end(item);
        }
        if let Some(error) = &self.error {
            media = media.notice(
                FloatingNotice::new((self.id.clone(), "error"), format!("Invalid SVG: {error}"))
                    .warning(),
            );
        }
        let parsed = self.rasters.borrow().parsed.clone();
        let Some(parsed) = parsed else {
            return if self.error.is_some() {
                media.overlay(common::message(
                    "This SVG can't be rendered",
                    "Switch to Source to fix it.",
                    cx,
                ))
            } else {
                media.overlay(common::busy(cx))
            };
        };
        let rasters = self.rasters.clone();
        let text = self.text.clone();
        media
            .content(parsed.width, parsed.height, move |placement, window, cx| {
                let scale = placement.scale * window.scale_factor();
                match Rasters::image(&rasters, scale, placement.settled, cx) {
                    Some(image) => img(ImageSource::Render(image))
                        .size_full()
                        .object_fit(ObjectFit::Fill)
                        .into_any_element(),
                    None => gpui::div().into_any_element(),
                }
            })
            .info(parsed.readout.clone())
            .on_copy("Copy SVG", move |_, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()))
            })
    }
}

#[cfg(test)]
#[path = "tests/svg_view.rs"]
mod tests;
