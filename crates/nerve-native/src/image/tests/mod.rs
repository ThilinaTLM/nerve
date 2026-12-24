use super::*;
use image::{Rgba, RgbaImage};

fn opts(max_dimension: u32, max_base64_bytes: usize) -> Options {
    Options {
        max_dimension,
        max_base64_bytes,
        accepted_formats: vec![Format::Png, Format::Jpeg, Format::Webp],
        output_formats: vec![Format::Png, Format::Jpeg],
    }
}

fn noisy(width: u32, height: u32) -> RgbaImage {
    let mut state = 0x1234_5678u32;
    RgbaImage::from_fn(width, height, |_, _| {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        let [a, b, c, _] = state.to_be_bytes();
        Rgba([a, b, c, 255])
    })
}

fn png(image: &RgbaImage) -> Vec<u8> {
    encode(
        &DynamicImage::ImageRgba8(image.clone()),
        Format::Png,
        true,
        JPEG_QUALITY,
    )
    .unwrap()
}

#[test]
fn unchanged_when_within_limits() {
    let data = png(&noisy(40, 30));
    let out = prepare(&data, &opts(100, 1 << 20)).unwrap();
    assert!(!out.changed);
    assert_eq!(out.data, data);
    assert_eq!((out.width, out.height), (40, 30));
}

#[test]
fn fits_inside_dimension_keeping_aspect() {
    let data = png(&noisy(128, 260));
    let out = prepare(&data, &opts(100, 1 << 22)).unwrap();
    assert!(out.changed);
    assert_eq!(out.format, Format::Png);
    assert_eq!((out.width, out.height), (49, 100));
    let decoded = image::load_from_memory(&out.data).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (49, 100));
}

#[test]
fn never_enlarges() {
    assert_eq!(fit(10, 20, 100), (10, 20));
}

#[test]
fn oversized_bytes_fall_back_to_jpeg_then_shrink() {
    let data = png(&noisy(200, 200));
    let limit = 20_000;
    assert!(base64_len(data.len()) > limit);
    let out = prepare(&data, &opts(1000, limit)).unwrap();
    assert!(out.changed);
    assert_eq!(out.format, Format::Jpeg);
    assert!(base64_len(out.data.len()) <= limit);
}

#[test]
fn png_only_output_shrinks() {
    let data = png(&noisy(200, 200));
    let mut o = opts(1000, 40_000);
    o.output_formats = vec![Format::Png];
    let out = prepare(&data, &o).unwrap();
    assert_eq!(out.format, Format::Png);
    assert!(out.width < 200);
}

#[test]
fn unreachable_limit_errors() {
    let data = png(&noisy(64, 64));
    assert!(prepare(&data, &opts(1000, 8)).is_err());
}

#[test]
fn garbage_is_rejected() {
    assert!(prepare(b"not an image", &opts(100, 1000)).is_err());
    assert!(prepare(b"", &opts(100, 1000)).is_err());
}

#[test]
fn gif_not_accepted_becomes_png() {
    let image = noisy(8, 8);
    let mut gif = Vec::new();
    DynamicImage::ImageRgba8(image)
        .write_to(&mut Cursor::new(&mut gif), ImageFormat::Gif)
        .unwrap();
    let out = prepare(&gif, &opts(100, 1 << 20)).unwrap();
    assert!(out.changed);
    assert_eq!(out.format, Format::Png);
}

#[test]
fn alpha_is_flattened_onto_white_for_jpeg() {
    let transparent = RgbaImage::from_pixel(4, 4, Rgba([0, 0, 0, 0]));
    let rgb = flatten_on_white(&DynamicImage::ImageRgba8(transparent));
    assert_eq!(rgb.get_pixel(0, 0).0, [255, 255, 255]);
}
