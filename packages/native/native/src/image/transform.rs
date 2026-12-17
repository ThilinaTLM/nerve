//! General-purpose image operations for the quick-script sandbox: inspect, or
//! crop → resize → encode. Plain Rust; the N-API adapter is `napi.rs`.
use super::{Format, JPEG_QUALITY, encode, reader};
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder};

/// Largest accepted encoded input for these operations.
const MAX_INPUT_BYTES: usize = 50 * 1024 * 1024;
/// Largest accepted source or result area. A decoded 40 MP RGBA frame is 160 MB,
/// and crop and resize each hold another copy next to it, so peak use stays
/// under ~0.5 GB (100 MP would be 1.2 GB).
const MAX_PIXELS: u64 = 40_000_000;
/// Decoder allocation cap: one RGBA8 frame at `MAX_PIXELS` plus headroom.
const MAX_TRANSFORM_ALLOC: u64 = 256 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    Inside,
    Cover,
    Fill,
}

impl Fit {
    pub(crate) fn parse(name: &str) -> Result<Self, String> {
        match name {
            "inside" => Ok(Self::Inside),
            "cover" => Ok(Self::Cover),
            "fill" => Ok(Self::Fill),
            other => Err(format!("Unsupported fit: {other}")),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Crop {
    pub left: u32,
    pub top: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Resize {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fit: Fit,
}

#[derive(Clone, Debug, Default)]
pub struct Transform {
    pub crop: Option<Crop>,
    pub resize: Option<Resize>,
    /// Png or Jpeg; defaults to the input format when that is png/jpeg, else png.
    pub format: Option<Format>,
    pub quality: Option<u8>,
}

pub struct Transformed {
    pub data: Vec<u8>,
    pub format: Format,
    pub width: u32,
    pub height: u32,
}

pub struct Info {
    pub format: Format,
    pub width: u32,
    pub height: u32,
}

fn check_input(data: &[u8]) -> Result<(), String> {
    if data.is_empty() {
        return Err("Image is empty".into());
    }
    if data.len() > MAX_INPUT_BYTES {
        return Err(format!(
            "Image exceeds the {MAX_INPUT_BYTES} byte input limit"
        ));
    }
    Ok(())
}

fn check_area(width: u32, height: u32, what: &str) -> Result<(), String> {
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(format!("{what} exceeds the 40 megapixel limit"));
    }
    Ok(())
}

pub(crate) fn image_info(data: &[u8]) -> Result<Info, String> {
    check_input(data)?;
    let probe = reader(data, MAX_TRANSFORM_ALLOC)?;
    let format = probe
        .format()
        .and_then(Format::from_image)
        .ok_or("Unsupported or unrecognized image format")?;
    let (width, height) = probe
        .into_decoder()
        .map_err(|error| format!("Could not decode image: {error}"))?
        .dimensions();
    check_area(width, height, "Image")?;
    Ok(Info {
        format,
        width,
        height,
    })
}

/// Target size for a resize of a `width`×`height` image.
fn target_size(width: u32, height: u32, resize: &Resize) -> Result<(u32, u32), String> {
    let positive = |v: Option<u32>| v.is_none_or(|v| v > 0);
    if !positive(resize.width) || !positive(resize.height) {
        return Err("resize width and height must be positive".into());
    }
    let (tw, th) = match (resize.width, resize.height) {
        (None, None) => return Err("resize needs a width or a height".into()),
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => (w, scaled(height, w, width)),
        (None, Some(h)) => (scaled(width, h, height), h),
    };
    match resize.fit {
        Fit::Cover | Fit::Fill => Ok((tw, th)),
        Fit::Inside => {
            if tw >= width && th >= height {
                return Ok((width, height));
            }
            let scale = (f64::from(tw) / f64::from(width)).min(f64::from(th) / f64::from(height));
            Ok((
                ((f64::from(width) * scale).round() as u32).clamp(1, tw),
                ((f64::from(height) * scale).round() as u32).clamp(1, th),
            ))
        }
    }
}

/// `value * to / from`, rounded, at least 1.
fn scaled(value: u32, to: u32, from: u32) -> u32 {
    ((f64::from(value) * f64::from(to) / f64::from(from)).round() as u32).max(1)
}

pub(crate) fn transform_image(data: &[u8], ops: &Transform) -> Result<Transformed, String> {
    check_input(data)?;
    if ops.quality.is_some_and(|q| !(1..=100).contains(&q)) {
        return Err("quality must be between 1 and 100".into());
    }
    let info = image_info(data)?;
    let output = match ops.format {
        Some(Format::Png) => Format::Png,
        Some(Format::Jpeg) => Format::Jpeg,
        Some(_) => return Err("format must be png or jpeg".into()),
        None if info.format == Format::Jpeg => Format::Jpeg,
        None => Format::Png,
    };

    // Validate everything that depends only on the header before decoding.
    let (mut width, mut height) = (info.width, info.height);
    if let Some(crop) = ops.crop {
        if crop.width == 0 || crop.height == 0 {
            return Err("crop width and height must be positive".into());
        }
        let right = u64::from(crop.left) + u64::from(crop.width);
        let bottom = u64::from(crop.top) + u64::from(crop.height);
        if right > u64::from(width) || bottom > u64::from(height) {
            return Err(format!("crop exceeds the image bounds ({width}x{height})"));
        }
        (width, height) = (crop.width, crop.height);
    }
    let target = ops
        .resize
        .map(|resize| target_size(width, height, &resize))
        .transpose()?;
    if let Some((w, h)) = target {
        check_area(w, h, "Resized image")?;
    }

    let decoded = reader(data, MAX_TRANSFORM_ALLOC)?
        .decode()
        .map_err(|error| format!("Could not decode image: {error}"))?;
    let has_alpha = decoded.color().has_alpha();
    let mut current = decoded;
    if let Some(crop) = ops.crop {
        current = current.crop_imm(crop.left, crop.top, crop.width, crop.height);
    }
    if let (Some(resize), Some((w, h))) = (ops.resize, target) {
        current = resize_to(current, w, h, resize.fit);
    }

    let encoded = encode(
        &current,
        output,
        has_alpha,
        ops.quality.unwrap_or(JPEG_QUALITY),
    )?;
    Ok(Transformed {
        data: encoded,
        format: output,
        width: current.width(),
        height: current.height(),
    })
}

fn resize_to(image: DynamicImage, width: u32, height: u32, fit: Fit) -> DynamicImage {
    if (image.width(), image.height()) == (width, height) {
        return image;
    }
    match fit {
        Fit::Inside | Fit::Fill => image.resize_exact(width, height, FilterType::Lanczos3),
        Fit::Cover => image.resize_to_fill(width, height, FilterType::Lanczos3),
    }
}

#[cfg(test)]
#[path = "tests/transform.rs"]
mod tests;
