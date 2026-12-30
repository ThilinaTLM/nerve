use super::*;

fn read(html: &str) -> Vec<Img> {
    let found = Reader::default().read(html);
    found.into_iter().map(|(_, img)| img).collect()
}

fn sources(html: &str) -> Vec<String> {
    read(html).into_iter().map(|img| img.src).collect()
}

#[test]
fn a_picture_has_a_source_for_each_theme() {
    let html = r#"<picture>
  <source media="(prefers-color-scheme: dark)" srcset="dark.webp 1x, dark@2x.webp 2x">
  <source media="(min-width: 600px)" srcset="wide.webp">
  <img src="light.webp" alt="A &quot;shot&quot;
     of it" width="400" height=50%>
</picture><img src="after.png">"#;
    let after = Img {
        src: "after.png".into(),
        ..Img::default()
    };
    assert_eq!(
        read(html),
        [
            Img {
                src: "light.webp".into(),
                dark: Some("dark.webp".into()),
                alt: "A \"shot\" of it".into(),
                size: (Some(400), None),
                href: None,
            },
            after
        ]
    );
}

#[test]
fn a_link_goes_with_the_images_in_it() {
    let images = read("<A HREF='https://x.test'><IMG SRC=a.png /></A><img src=b.png>");
    assert_eq!(images[0].href.as_deref(), Some("https://x.test"));
    assert_eq!(images[1].href, None);
}

#[test]
fn inline_tags_come_one_by_one() {
    let mut reader = Reader::default();
    assert!(reader.read("<a href='https://x.test'>").is_empty());
    let found = reader.read("<img src='a.png'>");
    assert_eq!(found[0].1.href.as_deref(), Some("https://x.test"));
}

#[test]
fn what_a_browser_does_not_show_is_left_out() {
    assert_eq!(
        sources(
            "<!-- <img src=a> --><script>'<img src=b>'</SCRIPT><style><img src=c></style><img src=d>"
        ),
        ["d"]
    );
    assert!(sources("<!-- <img src=a>").is_empty());
    assert!(sources("<script><img src=a>").is_empty());
    // An image in an attribute is text.
    assert_eq!(sources(r#"<p title="<img src=a>"><img src=b>"#), ["b"]);
}

#[test]
fn broken_tags_do_no_harm() {
    for html in [
        "<img",
        "<img src",
        "<img src=",
        "<img src=\"a",
        "<",
        "< img src=a>",
        "<img>",
        "<img =é src='a'",
    ] {
        assert!(sources(html).is_empty(), "{html}");
    }
    assert_eq!(sources("1 < 2 <img src=é.png>"), ["é.png"]);
    assert_eq!(
        decode("&&amp;&#x41;&#66;&bogus;&#xffffffff;é&"),
        "&&AB&bogus;&#xffffffff;é&"
    );
    // Finishes at once.
    assert!(sources(&"<a b='".repeat(200_001)).is_empty());
    assert!(sources(&"<!--".repeat(200_000)).is_empty());
    assert!(sources(&"<script>".repeat(200_000)).is_empty());
}
