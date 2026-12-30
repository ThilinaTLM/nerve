use super::*;

fn cleaned(svg: &str) -> String {
    String::from_utf8(without_files(svg.as_bytes()).into_owned()).unwrap()
}

fn svg(body: &str) -> String {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="8" height="8">{body}</svg>"#
    )
}

#[test]
fn addresses_of_files_are_removed() {
    for body in [
        r#"<image href="/etc/a.png" width="8"/>"#,
        r#"<image xlink:href='\\host\share\a.png'/>"#,
        r#"<filter><feImage href="&#47;etc/a.png"/></filter>"#,
        r#"<image href="data:/etc/a.png"/>"#,
        r#"<image href="file:///etc/a.png"/>"#,
    ] {
        let cleaned = cleaned(&svg(body));
        assert!(!cleaned.contains("href="), "{cleaned}");
        assert!(cleaned.ends_with("</svg>"), "{cleaned}");
    }
}

#[test]
fn embedded_pictures_and_references_stay() {
    let kept = svg(r##"<image href="data:image/png;base64,AAAA"/><use href="#a"/>"##);
    assert_eq!(cleaned(&kept), kept);
}

#[test]
fn hidden_addresses_leave_nothing() {
    let hidden = format!(
        r#"<!DOCTYPE svg [<!ENTITY a "<image href='/etc/a.png'/>">]>{}"#,
        svg("&a;")
    );
    assert_eq!(cleaned(&hidden), "");
    assert!(without_files(&[0x1f, 0x8b, 8, 0]).is_empty());
}

/// The reason for all this: fails if usvg stops reading files, or if a path
/// gets past the filter.
#[test]
fn a_picture_shows_no_other_file() {
    let secret = std::env::temp_dir().join(format!("nerve-svg-{}.png", std::process::id()));
    image::RgbaImage::from_pixel(8, 8, image::Rgba([255, 0, 0, 255]))
        .save(&secret)
        .unwrap();
    let picture = svg(&format!(
        r#"<image href="{}" width="8" height="8"/>"#,
        secret.display()
    ));
    let shown = |bytes: &[u8]| {
        let image = crate::files::previews::svg_renderer()
            .render_single_frame(bytes, 1.)
            .unwrap();
        image.as_bytes(0).unwrap().iter().any(|b| *b != 0)
    };
    let (raw, filtered) = (
        shown(picture.as_bytes()),
        shown(&without_files(picture.as_bytes())),
    );
    std::fs::remove_file(&secret).unwrap();
    assert!(raw);
    assert!(!filtered);
}
