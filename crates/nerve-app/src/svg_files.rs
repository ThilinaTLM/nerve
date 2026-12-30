//! Keeps SVG pictures from reading files. usvg, which gpui parses them with,
//! loads the file that an `<image>` names, from any path on this computer (on
//! Windows also from another one). A picture comes from a project, a tool or a
//! diagram's text, so each SVG passes here before gpui gets it. usvg has no
//! network access and runs no scripts.

use std::borrow::Cow;

use roxmltree::{Document, ParsingOptions};

/// `svg` without the addresses of pictures that are not in the SVG itself.
/// Nothing is left of one that hides them: compressed, or in XML entities.
pub fn without_files(svg: &[u8]) -> Cow<'_, [u8]> {
    // usvg also reads compressed files.
    if svg.starts_with(&[0x1f, 0x8b]) {
        return Cow::Owned(Vec::new());
    }
    // usvg refuses what is not UTF-8.
    let Ok(text) = std::str::from_utf8(svg) else {
        return Cow::Borrowed(svg);
    };
    let entities = text.contains("<!ENTITY");
    if !entities && !text.contains("href") {
        return Cow::Borrowed(svg);
    }
    // As usvg parses it, so what fails here fails there too.
    let options = ParsingOptions {
        allow_dtd: true,
        ..ParsingOptions::default()
    };
    let Ok(document) = Document::parse_with_options(text, options) else {
        return Cow::Borrowed(svg);
    };
    let addresses: Vec<_> = document
        .descendants()
        .filter(|node| matches!(node.tag_name().name(), "image" | "feImage"))
        .flat_map(|node| node.attributes())
        .filter(|a| a.name() == "href" && !is_embedded(a.value()))
        .map(|a| a.range())
        .collect();
    if addresses.is_empty() {
        return Cow::Borrowed(svg);
    }
    if entities {
        return Cow::Owned(Vec::new());
    }
    let mut out = svg.to_vec();
    for range in addresses {
        out[range].fill(b' ');
    }
    Cow::Owned(out)
}

/// A `data:` URL that usvg accepts as one; it takes any other for a path.
fn is_embedded(href: &str) -> bool {
    let is_data = href
        .get(..5)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("data:"));
    is_data && href.contains(',')
}

#[cfg(test)]
#[path = "tests/svg_files.rs"]
mod tests;
