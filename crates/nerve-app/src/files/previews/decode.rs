//! Decoding an image's bytes into something gpui paints. gpui decodes PNG,
//! JPEG, GIF and WebP (both animated), BMP, TIFF, ICO and SVG. The `image`
//! crate gpui builds has no AVIF decoder (that needs the C library dav1d),
//! so AVIF is reported as unsupported.

use std::io::Cursor;
use std::sync::{Arc, OnceLock};

use super::svg_view::svg_size;
use crate::svg_files::without_files;
use gpui::{ImageFormat, RenderImage, SvgRenderer};
use image::{Frame, ImageFormat as Sniffed, ImageReader, RgbaImage, imageops};

/// Textures are at most this many pixels on a side, which every GPU backend
/// gpui uses accepts. Larger images are shown from a downscaled copy; the
/// readout keeps the real size.
pub const MAX_TEXTURE_SIDE: u32 = 8192;

pub struct Decoded {
    pub image: Arc<RenderImage>,
    /// The image's own size.
    pub width: u32,
    pub height: u32,
    /// `PNG`, `JPEG`, ...
    pub format_name: &'static str,
    pub format: ImageFormat,
    /// Size of the file.
    pub bytes: usize,
}

impl Decoded {
    /// `1920×1080 · PNG · 1.2 MB`.
    pub fn readout(&self) -> String {
        format!(
            "{}×{} · {} · {}",
            self.width,
            self.height,
            self.format_name,
            format_size(self.bytes as u64)
        )
    }
}

/// The renderer for SVG pictures (system fonts are loaded once).
pub fn svg_renderer() -> SvgRenderer {
    static RENDERER: OnceLock<SvgRenderer> = OnceLock::new();
    RENDERER
        .get_or_init(crate::mermaid::diagram_svg_renderer)
        .clone()
}

/// What format `bytes` are, by content.
fn sniff(bytes: &[u8]) -> Result<(ImageFormat, &'static str), String> {
    match image::guess_format(bytes) {
        Ok(Sniffed::Png) => Ok((ImageFormat::Png, "PNG")),
        Ok(Sniffed::Jpeg) => Ok((ImageFormat::Jpeg, "JPEG")),
        Ok(Sniffed::Gif) => Ok((ImageFormat::Gif, "GIF")),
        Ok(Sniffed::WebP) => Ok((ImageFormat::Webp, "WebP")),
        Ok(Sniffed::Bmp) => Ok((ImageFormat::Bmp, "BMP")),
        Ok(Sniffed::Tiff) => Ok((ImageFormat::Tiff, "TIFF")),
        Ok(Sniffed::Ico) => Ok((ImageFormat::Ico, "ICO")),
        Ok(Sniffed::Avif) => Err("AVIF images can't be previewed".into()),
        Ok(other) => Err(format!("{other:?} images can't be previewed")),
        Err(_) => {
            let head = &bytes[..bytes.len().min(2048)];
            if String::from_utf8_lossy(head).contains("<svg") {
                Ok((ImageFormat::Svg, "SVG"))
            } else {
                Err("not a supported image".into())
            }
        }
    }
}

/// Decodes `bytes`; run it off the main thread.
pub fn decode(bytes: &[u8]) -> Result<Decoded, String> {
    let (format, format_name) = sniff(bytes)?;
    let shown = match format {
        ImageFormat::Svg => without_files(bytes),
        _ => bytes.into(),
    };
    let image = gpui::Image::from_bytes(format, shown.into_owned())
        .to_image_data(svg_renderer())
        .map_err(|e| format!("{e:#}").lines().next().unwrap_or("").to_string())?;
    if image.frame_count() == 0 {
        return Err("the image has no pixels".into());
    }
    let size = image.size(0);
    let (mut width, mut height) = (size.width.0.max(0) as u32, size.height.0.max(0) as u32);
    if format == ImageFormat::Svg {
        // gpui rasterises an SVG at twice its size.
        (width, height) = ((width / 2).max(1), (height / 2).max(1));
    }
    let image = if size.width.0.max(size.height.0) as u32 > MAX_TEXTURE_SIDE {
        downscaled(&image, size.width.0 as u32, size.height.0 as u32)?
    } else {
        image
    };
    Ok(Decoded {
        image,
        width,
        height,
        format_name,
        format,
        bytes: bytes.len(),
    })
}

/// The largest badge, in pixels. A page of a web address that only looks like a
/// badge's, or a picture made to take up memory, is larger.
const MAX_BADGE: (u32, u32) = (800, 64);

/// Decodes a badge from the web, if it is as small as one.
pub fn decode_badge(bytes: &[u8]) -> Result<Decoded, String> {
    let size = match sniff(bytes)?.0 {
        ImageFormat::Svg => std::str::from_utf8(bytes)
            .ok()
            .and_then(svg_size)
            .map(|size| (size.width.ceil() as u32, size.height.ceil() as u32)),
        _ => ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .ok()
            .and_then(|reader| reader.into_dimensions().ok()),
    };
    match size {
        Some((width, height)) if width <= MAX_BADGE.0 && height <= MAX_BADGE.1 => decode(bytes),
        _ => Err("not the size of a badge".into()),
    }
}

/// A copy of `image` (every frame) that fits [`MAX_TEXTURE_SIDE`].
fn downscaled(image: &RenderImage, width: u32, height: u32) -> Result<Arc<RenderImage>, String> {
    let ratio = MAX_TEXTURE_SIDE as f64 / width.max(height) as f64;
    let new_width = ((width as f64 * ratio).round() as u32).max(1);
    let new_height = ((height as f64 * ratio).round() as u32).max(1);
    let mut frames = Vec::with_capacity(image.frame_count());
    for ix in 0..image.frame_count() {
        let pixels = image.as_bytes(ix).ok_or("a frame has no pixels")?;
        // The channel order (BGRA) is irrelevant to resizing.
        let frame = RgbaImage::from_raw(width, height, pixels.to_vec())
            .ok_or("a frame has an unexpected size")?;
        let resized = imageops::resize(
            &frame,
            new_width,
            new_height,
            imageops::FilterType::Triangle,
        );
        frames.push(Frame::from_parts(resized, 0, 0, image.delay(ix)));
    }
    Ok(Arc::new(RenderImage::new(frames)))
}

/// `1.2 MB`, `340 B`.
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024. && unit < UNITS.len() - 1 {
        value /= 1024.;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
#[path = "tests/decode.rs"]
mod tests;
