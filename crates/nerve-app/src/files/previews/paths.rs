//! Pure rules of a file's rendered view: which project file a link or image
//! address names, and what Markdown text is not shown.

use crate::markdown::links::{parse_local_file_href, split_path_line_suffix};

/// A link to a project file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileLink {
    /// Project-relative, `/`-separated, without `.` or `..`.
    pub path: String,
    pub line: Option<u32>,
}

/// The project file that `href` (written in the file at `file`) names, for
/// links and images alike. Relative addresses resolve against the file's
/// folder and a leading `/` against the project root, as on GitHub.
/// `None` for web and other URLs, `file:` links, anchors, and addresses that
/// climb out of the project.
pub fn resolve_relative(file: &str, href: &str) -> Option<String> {
    file_link(file, href).map(|link| link.path)
}

/// [`resolve_relative`] with the line a link asks for: `a.rs:42` or `a.rs#L42`.
pub fn file_link(file: &str, href: &str) -> Option<FileLink> {
    let href = href.trim();
    if href.is_empty()
        || href.starts_with('#')
        || href.len() >= 5 && href[..5].eq_ignore_ascii_case("file:")
    {
        return None;
    }
    let (address, fragment) = match href.split_once('#') {
        Some((address, fragment)) => (address, Some(fragment)),
        None => (href, None),
    };
    let (address, suffix_line) = split_path_line_suffix(address);
    let decoded = parse_local_file_href(address)?.replace('\\', "/");
    let decoded = decoded.as_str();
    let drive = decoded.as_bytes().get(1) == Some(&b':');
    if decoded.is_empty() || drive || decoded.starts_with("//") {
        return None;
    }
    let mut parts: Vec<&str> = if decoded.starts_with('/') {
        Vec::new()
    } else {
        let mut parts: Vec<&str> = file.split('/').filter(|p| !p.is_empty()).collect();
        parts.pop();
        parts
    };
    for part in decoded.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    if parts.is_empty() {
        return None;
    }
    Some(FileLink {
        path: parts.join("/"),
        line: suffix_line.or_else(|| fragment.and_then(fragment_line)),
    })
}

/// `L42` and `L42-L50` (GitHub's line anchors) name line 42.
fn fragment_line(fragment: &str) -> Option<u32> {
    let rest = fragment.strip_prefix('L')?;
    let digits = rest.split(['-', 'C']).next()?;
    digits.parse().ok().filter(|line| *line > 0)
}

/// Byte length of the front matter at the start of `text` (`---` YAML or
/// `+++` TOML, closed by the same line; `...` also closes YAML), including
/// its closing line; 0 when there is none.
pub fn front_matter_len(text: &str) -> usize {
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let bom = text.len() - body.len();
    let mut lines = body.split_inclusive('\n');
    let Some(first) = lines.next() else {
        return 0;
    };
    let fence = match first.trim_end() {
        "---" => "---",
        "+++" => "+++",
        _ => return 0,
    };
    let mut len = first.len();
    for line in lines {
        len += line.len();
        let line = line.trim_end();
        if line == fence || (fence == "---" && line == "...") {
            return bom + len;
        }
    }
    0
}

/// The Markdown that is shown: `text` without its front matter.
pub fn without_front_matter(text: &str) -> &str {
    &text[front_matter_len(text)..]
}

/// Whether the rendered Markdown of `text` shows nothing (only front matter,
/// comments or blank lines): the file tab then opens in Source.
pub fn renders_empty(text: &str) -> bool {
    crate::markdown::MarkdownDoc::new(without_front_matter(text), false)
        .blocks()
        .next()
        .is_none()
}

#[cfg(test)]
#[path = "tests/paths.rs"]
mod tests;
