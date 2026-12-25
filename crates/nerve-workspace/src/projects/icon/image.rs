//! What an icon candidate is, from its extension and first bytes.

use std::sync::LazyLock;

use regex::Regex;

const MAX_SVG_BYTES: u64 = 1024 * 1024;
const MAX_RASTER_BYTES: u64 = 12 * 1024 * 1024;
const SVG_HEAD: usize = 64 * 1024;

/// Node's `extname`, lowercased, without the dot.
pub(super) fn extension(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or_default();
    match name.rfind('.') {
        Some(dot) if dot > 0 && name != ".." => name[dot + 1..].to_lowercase(),
        _ => String::new(),
    }
}

pub fn icon_mime_type(path: &str) -> Option<&'static str> {
    Some(match extension(path).as_str() {
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "webp" => "image/webp",
        "jpg" | "jpeg" => "image/jpeg",
        "ico" => "image/x-icon",
        _ => return None,
    })
}

/// Upper bound for reading a candidate; rasters are normalized before serving.
pub fn max_icon_bytes(path: &str) -> u64 {
    if extension(path) == "svg" {
        MAX_SVG_BYTES
    } else {
        MAX_RASTER_BYTES
    }
}

fn pattern(cell: &'static LazyLock<Option<Regex>>) -> Option<&'static Regex> {
    cell.as_ref()
}

macro_rules! regex {
    ($pattern:literal) => {{
        static CELL: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new($pattern).ok());
        pattern(&CELL)
    }};
}

fn matches(regex: Option<&Regex>, text: &str) -> bool {
    regex.is_some_and(|regex| regex.is_match(text))
}

fn svg_head(bytes: &[u8]) -> std::borrow::Cow<'_, str> {
    String::from_utf8_lossy(&bytes[..bytes.len().min(SVG_HEAD)])
}

/// The bytes are of the extension's type, and an SVG runs and loads nothing.
pub fn is_plausible_image(bytes: &[u8], path: &str) -> bool {
    match extension(path).as_str() {
        "png" => bytes.starts_with(&[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
        "jpg" | "jpeg" => bytes.len() >= 3 && bytes[0] == 0xff && bytes[1] == 0xd8,
        "webp" => bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
        "ico" => bytes.len() >= 6 && bytes[..4] == [0, 0, 1, 0],
        "svg" => {
            let source = svg_head(bytes);
            matches(regex!(r"(?i)<svg(?:\s|>)"), &source)
                && !matches(regex!(r"(?i)<(?:script|foreignObject)(?:\s|>)"), &source)
                && !matches(regex!(r"(?i)\son[a-z]+\s*="), &source)
                && !matches(
                    regex!(r#"(?i)(?:href|src)\s*=\s*["'](?:https?:)?//"#),
                    &source,
                )
        }
        _ => false,
    }
}

fn little(bytes: &[u8], at: usize, length: usize) -> u64 {
    bytes[at..at + length]
        .iter()
        .rev()
        .fold(0, |value, byte| value << 8 | u64::from(*byte))
}

fn capture<'a>(regex: Option<&Regex>, text: &'a str) -> Option<&'a str> {
    Some(regex?.captures(text)?.get(1)?.as_str())
}

/// `parseFloat` of digits and dots.
fn leading_number(text: &str) -> Option<f64> {
    let mut end = text.len();
    if let Some((second, _)) = text.match_indices('.').nth(1) {
        end = second;
    }
    text[..end].parse().ok()
}

fn svg_dimensions(source: &str) -> Option<(f64, f64)> {
    let tag = regex!(r"(?i)<svg\b[^>]*>")?.find(source)?.as_str();
    let view_box = capture(regex!(r#"(?i)\bviewBox\s*=\s*["']([^"']+)["']"#), tag);
    if let Some(view_box) = view_box {
        let parts: Vec<f64> = nerve_compat::text::trim(view_box)
            .split(|c: char| c == ',' || nerve_compat::text::is_whitespace(c))
            .filter(|part| !part.is_empty())
            .map(|part| part.parse().unwrap_or(f64::NAN))
            .collect();
        if let [_, _, width, height] = parts[..]
            && width > 0.0
            && height > 0.0
        {
            return Some((width, height));
        }
    }
    let width = capture(
        regex!(r#"(?i)\bwidth\s*=\s*["']([0-9.]+)(?:px)?["']"#),
        tag,
    )
    .and_then(leading_number)?;
    let height = capture(
        regex!(r#"(?i)\bheight\s*=\s*["']([0-9.]+)(?:px)?["']"#),
        tag,
    )
    .and_then(leading_number)?;
    (width > 0.0 && height > 0.0).then_some((width, height))
}

/// The intrinsic size from the header, when it is simple to read.
pub fn image_dimensions(bytes: &[u8], path: &str) -> Option<(f64, f64)> {
    match extension(path).as_str() {
        "png" => (bytes.len() >= 24).then(|| {
            let big = |at: usize| {
                f64::from(u32::from_be_bytes([
                    bytes[at],
                    bytes[at + 1],
                    bytes[at + 2],
                    bytes[at + 3],
                ]))
            };
            (big(16), big(20))
        }),
        // Only the extended header stores the canvas size simply.
        "webp" => (bytes.len() >= 30 && &bytes[12..16] == b"VP8X").then(|| {
            (
                (little(bytes, 24, 3) + 1) as f64,
                (little(bytes, 27, 3) + 1) as f64,
            )
        }),
        "ico" => {
            let count = if bytes.len() >= 6 {
                little(bytes, 4, 2) as usize
            } else {
                0
            };
            let side = |byte: u8| if byte == 0 { 256.0 } else { f64::from(byte) };
            let mut largest: Option<(f64, f64)> = None;
            for index in 0..count {
                let offset = 6 + index * 16;
                if offset + 2 > bytes.len() {
                    break;
                }
                let (width, height) = (side(bytes[offset]), side(bytes[offset + 1]));
                if largest.is_none_or(|(known, _)| width > known) {
                    largest = Some((width, height));
                }
            }
            largest
        }
        "svg" => svg_dimensions(&svg_head(bytes)),
        _ => None,
    }
}

/// The score once the shape of a candidate is known.
pub fn dimension_score(bytes: &[u8], path: &str) -> f64 {
    let Some((width, height)) = image_dimensions(bytes, path) else {
        return 0.0;
    };
    let short = width.min(height);
    let mut score = 0.0;
    if width.max(height) / short.max(1.0) > 1.3 {
        score -= 20.0;
    }
    if path.to_lowercase().ends_with(".svg") {
        return score;
    }
    if short < 32.0 {
        score -= 12.0;
    } else if short >= 64.0 {
        score += 4.0;
    }
    score
}
