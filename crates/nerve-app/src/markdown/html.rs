//! The pictures of raw HTML: `<img>`, the variants of a `<picture>` for the
//! colour theme, and a link around them. READMEs embed screenshots this way.
//!
//! This only reads: an image's address, alt text and size, and a link's
//! address. Everything else in the HTML is left out (scripts, styles, event
//! handlers, frames, text), so nothing of it can run or be shown. The
//! addresses go the way of a Markdown image's: a file of the project is
//! loaded, nothing is fetched from the web, and a click opens only files and
//! web pages.

use std::borrow::Cow;

/// An `<img>`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Img {
    pub src: String,
    /// The address for a dark theme.
    pub dark: Option<String>,
    pub alt: String,
    /// `width` and `height` in pixels.
    pub size: (Option<u32>, Option<u32>),
    /// Where the link around it goes.
    pub href: Option<String>,
}

/// Elements whose content is not markup, or not part of the page.
const OPAQUE: [&str; 7] = [
    "script", "style", "template", "textarea", "title", "iframe", "noscript",
];
/// The largest size an image can ask for.
const MAX_SIDE: u32 = 4096;

/// Reads HTML in pieces: a block at once, inline tags one by one.
#[derive(Debug, Default)]
pub struct Reader {
    /// The open link's address.
    href: Option<String>,
    /// The open `<picture>`'s sources.
    picture: Option<Sources>,
}

#[derive(Debug, Default)]
struct Sources {
    light: Option<String>,
    dark: Option<String>,
}

impl Reader {
    /// The images in `html`, with the byte offset of each one's tag.
    pub fn read(&mut self, html: &str) -> Vec<(usize, Img)> {
        let mut out = Vec::new();
        let mut at = 0;
        // What does not end (a comment, a tag, a script) hides the rest, as in
        // a browser. That also keeps the time linear.
        while let Some(open) = html[at..].find('<').map(|i| at + i) {
            let rest = &html[open..];
            if let Some(comment) = rest.strip_prefix("<!--") {
                let Some(end) = comment.find("-->") else {
                    break;
                };
                at = open + 4 + end + 3;
                continue;
            }
            let Some(tag) = Tag::parse(rest) else {
                at = open + 1;
                continue;
            };
            let Some(len) = tag.len else { break };
            at = open + len;
            if !tag.closing && OPAQUE.contains(&tag.name.as_str()) {
                let Some(end) = find_closing(&html[at..], &tag.name) else {
                    break;
                };
                at += end;
                continue;
            }
            if let Some(img) = self.tag(&tag) {
                out.push((open, img));
            }
        }
        out
    }

    fn tag(&mut self, tag: &Tag) -> Option<Img> {
        match (tag.name.as_str(), tag.closing) {
            ("a", false) => self.href = tag.address("href"),
            ("a", true) => self.href = None,
            ("picture", false) => self.picture = Some(Sources::default()),
            ("picture", true) => self.picture = None,
            ("source", false) => {
                let sources = self.picture.as_mut()?;
                let media = tag.get("media")?.to_ascii_lowercase();
                // The first candidate of `a.png 1x, b.png 2x`.
                let src = tag.address("srcset")?;
                let src = src.split_whitespace().next()?.trim_end_matches(',');
                let slot = match media.split_whitespace().collect::<String>().as_str() {
                    "(prefers-color-scheme:dark)" => &mut sources.dark,
                    "(prefers-color-scheme:light)" => &mut sources.light,
                    _ => return None,
                };
                slot.get_or_insert_with(|| src.to_string());
            }
            ("img", false) => {
                let (light, dark) = match &self.picture {
                    Some(sources) => (sources.light.clone(), sources.dark.clone()),
                    None => (None, None),
                };
                let alt = tag.get("alt").unwrap_or_default();
                return Some(Img {
                    src: light.or_else(|| tag.address("src"))?,
                    dark,
                    alt: alt.split_whitespace().collect::<Vec<_>>().join(" "),
                    size: (tag.pixels("width"), tag.pixels("height")),
                    href: self.href.clone(),
                });
            }
            _ => {}
        }
        None
    }
}

struct Tag<'a> {
    /// In lower case.
    name: String,
    closing: bool,
    attributes: Vec<(&'a str, &'a str)>,
    /// Up to and with its `>`; `None` when it has none.
    len: Option<usize>,
}

impl<'a> Tag<'a> {
    /// The tag at the start of `html`, or `None` if the `<` starts none.
    fn parse(html: &'a str) -> Option<Self> {
        let rest = html.strip_prefix('<')?;
        let (closing, rest) = match rest.strip_prefix('/') {
            Some(rest) => (true, rest),
            None => (false, rest),
        };
        if !rest.starts_with(|c: char| c.is_ascii_alphabetic()) {
            return None;
        }
        let is_end = |c: char| c.is_ascii_whitespace() || c == '/' || c == '>';
        let (name, mut rest) = rest.split_at(rest.find(is_end).unwrap_or(rest.len()));
        let mut tag = Self {
            name: name.to_ascii_lowercase(),
            closing,
            attributes: Vec::new(),
            len: None,
        };
        loop {
            rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
            if let Some(after) = rest.strip_prefix('>') {
                tag.len = Some(html.len() - after.len());
                return Some(tag);
            }
            if rest.is_empty() {
                return Some(tag);
            }
            // A stray `=` starts a name, as in a browser.
            let end = rest
                .char_indices()
                .skip(1)
                .find(|(_, c)| is_end(*c) || *c == '=')
                .map_or(rest.len(), |(i, _)| i);
            let (name, after) = rest.split_at(end);
            rest = after;
            let spaced = after.trim_start_matches(|c: char| c.is_ascii_whitespace());
            let mut value = "";
            if let Some(after) = spaced.strip_prefix('=') {
                let after = after.trim_start_matches(|c: char| c.is_ascii_whitespace());
                let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''));
                (value, rest) = match quote {
                    Some(quote) => match after[1..].split_once(quote) {
                        Some(parts) => parts,
                        // The quote never ends.
                        None => return Some(tag),
                    },
                    None => after.split_at(
                        after
                            .find(|c: char| c.is_ascii_whitespace() || c == '>')
                            .unwrap_or(after.len()),
                    ),
                };
            }
            tag.attributes.push((name, value));
        }
    }

    /// The first attribute of that name, decoded.
    fn get(&self, name: &str) -> Option<Cow<'a, str>> {
        self.attributes
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, value)| decode(value))
    }

    /// An attribute that holds addresses, without control characters, which
    /// browsers drop too.
    fn address(&self, name: &str) -> Option<String> {
        let value = self.get(name)?;
        let value: String = value
            .chars()
            .map(|c| if c == '\n' || c == '\t' { ' ' } else { c })
            .filter(|c| !c.is_control())
            .collect();
        let value = value.trim();
        (!value.is_empty()).then(|| value.to_string())
    }

    /// `400` or `400px`; not `50%`.
    fn pixels(&self, name: &str) -> Option<u32> {
        let value = self.get(name)?;
        let value = value.trim();
        let value: f32 = value.strip_suffix("px").unwrap_or(value).parse().ok()?;
        (value >= 1.).then(|| (value as u32).min(MAX_SIDE))
    }
}

/// Where the closing tag of `name` starts.
fn find_closing(html: &str, name: &str) -> Option<usize> {
    let bytes = html.as_bytes();
    html.match_indices("</").map(|(at, _)| at).find(|at| {
        bytes
            .get(at + 2..at + 2 + name.len())
            .is_some_and(|b| b.eq_ignore_ascii_case(name.as_bytes()))
    })
}

/// The character references that occur in addresses and alt texts.
fn decode(value: &str) -> Cow<'_, str> {
    if !value.contains('&') {
        return Cow::Borrowed(value);
    }
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        // The longest name is short, so a lone `&` costs little.
        let end = rest.bytes().take(12).position(|b| b == b';');
        let decoded = end.and_then(|end| Some((reference(&rest[1..end])?, end + 1)));
        let (ch, len) = decoded.unwrap_or(('&', 1));
        out.push(ch);
        rest = &rest[len..];
    }
    out.push_str(rest);
    Cow::Owned(out)
}

fn reference(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16),
            None => number.parse(),
        };
        return char::from_u32(code.ok()?);
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        _ => return None,
    })
}

#[cfg(test)]
#[path = "tests/html.rs"]
mod tests;
