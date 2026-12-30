use super::*;

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let image = RgbaImage::from_pixel(width, height, image::Rgba([10, 20, 30, 255]));
    image
        .write_to(&mut std::io::Cursor::new(&mut bytes), Sniffed::Png)
        .unwrap();
    bytes
}

#[test]
fn a_png_decodes_with_its_size_and_readout() {
    let decoded = decode(&png(40, 20)).unwrap();
    assert_eq!((decoded.width, decoded.height), (40, 20));
    assert!(decoded.readout().starts_with("40×20 · PNG · "));
}

#[test]
fn images_beyond_the_texture_limit_are_downscaled_but_keep_their_size() {
    let decoded = decode(&png(MAX_TEXTURE_SIDE + 100, 4)).unwrap();
    assert_eq!(decoded.width, MAX_TEXTURE_SIDE + 100);
    let shown = decoded.image.size(0);
    assert_eq!(shown.width.0 as u32, MAX_TEXTURE_SIDE);
}

#[test]
fn unsupported_and_unknown_bytes_say_why() {
    assert!(decode(b"not an image").is_err());
    let avif = b"\0\0\0\x1cftypavif\0\0\0\0avifmif1miaf";
    assert!(decode(avif).err().unwrap().contains("AVIF"));
}

#[test]
fn sizes_are_human_readable() {
    assert_eq!(format_size(340), "340 B");
    assert_eq!(format_size(1536), "1.5 KB");
    assert_eq!(format_size(5 * 1024 * 1024), "5.0 MB");
}

#[test]
fn a_badge_is_small() {
    let svg = |size: &str| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" {size}/>"#);
    assert!(decode_badge(svg(r#"width="90" height="20""#).as_bytes()).is_ok());
    assert!(decode_badge(svg(r#"width="90000" height="20""#).as_bytes()).is_err());
    assert!(decode_badge(svg("").as_bytes()).is_err());
    assert!(decode_badge(&png(90, 20)).is_ok());
    assert!(decode_badge(&png(90, 200)).is_err());
}
