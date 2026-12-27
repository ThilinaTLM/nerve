use super::*;

#[test]
fn a_pasted_bitmap_is_saved_as_png() {
    let mut bitmap = std::io::Cursor::new(Vec::new());
    image::RgbImage::new(2, 1)
        .write_to(&mut bitmap, image::ImageFormat::Bmp)
        .unwrap();
    let (mime, bytes) = upload_form(ImageFormat::Bmp, bitmap.into_inner());
    assert_eq!(mime, "image/png");
    assert!(bytes.starts_with(b"\x89PNG"));
    // What the model can read is left alone.
    let svg = b"<svg/>".to_vec();
    assert_eq!(
        upload_form(ImageFormat::Svg, svg.clone()),
        ("image/svg+xml", svg)
    );
}
