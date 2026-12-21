//! A Markdown file's front matter as a list of fields, for the page's
//! metadata card. Only what a card needs is read: top-level `key: value`
//! pairs of YAML (plain, quoted, and `>` / `|` block scalars; nested lines
//! stay as the field's text) and `key = value` lines of TOML.

use super::paths::front_matter_len;

/// One top-level field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub key: String,
    pub value: String,
}

/// The fields of `text`'s front matter; empty when it has none.
pub fn fields(text: &str) -> Vec<Field> {
    let len = front_matter_len(text);
    if len == 0 {
        return Vec::new();
    }
    let block = text.strip_prefix('\u{feff}').unwrap_or(text);
    let block = &block[..len - (text.len() - block.len())];
    let mut lines: Vec<&str> = block.lines().collect();
    let toml = lines.first().is_some_and(|l| l.trim_end() == "+++");
    lines.remove(0);
    lines.pop();
    if toml {
        toml_fields(&lines)
    } else {
        yaml_fields(&lines)
    }
}

fn unquote(value: &str) -> String {
    let value = value.trim();
    for quote in ['"', '\''] {
        if let Some(inner) = value
            .strip_prefix(quote)
            .and_then(|v| v.strip_suffix(quote))
        {
            return inner.to_string();
        }
    }
    value.to_string()
}

fn toml_fields(lines: &[&str]) -> Vec<Field> {
    lines
        .iter()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .filter(|(k, _)| !k.trim().is_empty())
        .map(|(k, v)| Field {
            key: k.trim().to_string(),
            value: unquote(v),
        })
        .collect()
}

fn yaml_fields(lines: &[&str]) -> Vec<Field> {
    let mut out: Vec<Field> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        let top = !line.starts_with([' ', '\t', '#', '-']) && !line.trim().is_empty();
        let Some((key, rest)) = line.split_once(':').filter(|_| top) else {
            continue;
        };
        let rest = rest.trim();
        let start = i;
        while i < lines.len() && (lines[i].starts_with([' ', '\t']) || lines[i].trim().is_empty()) {
            i += 1;
        }
        let body: Vec<&str> = lines[start..i].iter().map(|l| l.trim()).collect();
        let body: Vec<&str> = {
            let end = body
                .iter()
                .rposition(|l| !l.is_empty())
                .map_or(0, |p| p + 1);
            body[..end].to_vec()
        };
        let value = if rest.starts_with(['>', '|']) {
            let sep = if rest.starts_with('>') { " " } else { "\n" };
            body.join(sep)
        } else if rest.is_empty() {
            body.join("\n")
        } else if body.is_empty() {
            unquote(rest)
        } else {
            let mut all = vec![rest];
            all.extend(&body);
            unquote(&all.join(" "))
        };
        out.push(Field {
            key: key.trim().to_string(),
            value,
        });
    }
    out
}

#[cfg(test)]
#[path = "tests/front_matter.rs"]
mod tests;
