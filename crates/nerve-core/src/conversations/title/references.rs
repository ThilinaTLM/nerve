//! Protects URLs, mentions and paths before the prose is normalized.

use super::images::{IMAGE, normalize_images};
use super::js::{self, js};
use super::{has_file_reference, is_only_file_reference, strip_code_blocks, strip_markdown};
use nerve_compat::text;
use std::collections::HashMap;
use url::Url;

pub(crate) struct Reference {
    pub display: String,
    pub identity: String,
    pub label: Option<String>,
}

impl Reference {
    pub fn new(display: impl Into<String>, identity: impl Into<String>) -> Reference {
        Reference {
            display: display.into(),
            identity: identity.into(),
            label: None,
        }
    }
}

pub(crate) fn placeholder(index: usize) -> String {
    format!("\u{E000}{index}\u{E001}")
}

fn record(references: &mut Vec<Reference>, reference: Reference) -> String {
    references.push(reference);
    placeholder(references.len() - 1)
}

js!(SEGMENT, r"^[\p{L}][\p{L}\p{N}._\-]*$", "u");
js!(HEX, r"^[a-f\d]{8,}$", "iu");
js!(CAMEL, r"[a-z][A-Z].*[a-z][A-Z]", "u");
js!(DIGITS, r"^\d+$", "u");
js!(SHA, r"^[a-f\d]{7,40}$", "iu");
js!(
    TICKET,
    r"^\/(?:jira\/)?browse\/([A-Z][A-Z\d]*-\d+)(?:\/|$)",
    "u"
);

fn readable_segment(segment: &str) -> bool {
    let length = nerve_compat::utf16::len(segment);
    (1..=28).contains(&length)
        && js::test(&SEGMENT, segment)
        && !js::test(&HEX, segment)
        && !js::test(&CAMEL, segment)
        && segment.chars().filter(char::is_ascii_digit).count() * 3 < length
}

fn recognize_url(raw: &str) -> Option<Reference> {
    let url = Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let parts: Vec<&str> = url.path().split('/').filter(|p| !p.is_empty()).collect();
    let hostname = url.host_str()?;
    let host = match url.port() {
        Some(port) => format!("{hostname}:{port}"),
        None => hostname.to_owned(),
    };
    if matches!(hostname, "github.com" | "www.github.com")
        && let [owner, repo, kind, id, ..] = parts[..]
    {
        let repository = format!(
            "github:{}/{}",
            text::to_lower_case(owner),
            text::to_lower_case(repo)
        );
        if matches!(kind, "pull" | "issues") && js::test(&DIGITS, id) {
            let label = if kind == "pull" { "PR" } else { "issue" };
            return Some(Reference::new(
                format!("{label} {owner}/{repo}#{id}"),
                format!("{repository}/{kind}/{id}"),
            ));
        }
        if kind == "commit" && js::test(&SHA, id) {
            return Some(Reference::new(
                format!("commit {owner}/{repo}@{}", &id[..7]),
                format!("{repository}/commit/{}", id.to_ascii_lowercase()),
            ));
        }
    }
    if let Some(ticket) = js::matches(&TICKET, url.path())
        .next()
        .and_then(|found| found.get(1))
    {
        return Some(Reference::new(ticket, format!("{host}:{ticket}")));
    }
    let mut segments = vec![host.strip_prefix("www.").unwrap_or(&host)];
    for segment in parts.iter().take(2) {
        if !readable_segment(segment) || (*segment == "d" && parts[0] == "file") {
            break;
        }
        segments.push(segment);
    }
    // The identity deliberately excludes credentials, query strings and fragments.
    Some(Reference::new(
        segments.join("/"),
        format!("{host}{}", url.path()),
    ))
}

js!(
    GENERIC_LABEL,
    r"^(?:this|here|link|pr|the pr|issue|commit)$",
    "iu"
);
js!(KIND_PREFIX, r"^(?:PR|issue|commit) ", "u");
js!(BARE_LABEL, r"^(?:#?\d+|https?:\/\/\S+)$", "iu");

fn descriptive_label(label: &str, reference: &Reference) -> Option<String> {
    let stripped = strip_markdown(label);
    let plain = text::trim(&stripped);
    if js::test(&GENERIC_LABEL, plain) {
        return None;
    }
    let identifier = js::replace(&KIND_PREFIX, &reference.display, "");
    if text::to_lower_case(plain).contains(&text::to_lower_case(&identifier))
        || js::test(&BARE_LABEL, plain)
    {
        return None;
    }
    (!plain.is_empty()).then(|| plain.to_owned())
}

js!(LINK, r"\[([^\]\n]*)\]\((https?:\/\/[^\s)]+)\)", "giu");
js!(BARE_URL, r"<?`?https?:\/\/[^\s<>`]+`?>?", "giu");
js!(SHORTHAND, r"\b[\w.\-]+\/[\w.\-]+#\d+\b", "gu");

pub(crate) fn protect_references(input: &str) -> (String, Vec<Reference>) {
    let mut references = Vec::new();
    let normalized = normalize_images(&strip_code_blocks(input));
    let mut pieces = normalized.split(IMAGE);
    let mut value = pieces.next().unwrap_or_default().to_owned();
    for piece in pieces {
        value.push_str(&record(&mut references, Reference::new(IMAGE, "image")));
        value.push_str(piece);
    }
    let value = js::replace_with(&LINK, &value, |found| {
        match recognize_url(found.get(2).unwrap_or_default()) {
            Some(mut reference) => {
                reference.label = descriptive_label(found.get(1).unwrap_or_default(), &reference);
                record(&mut references, reference)
            }
            None => found.all().to_owned(),
        }
    });
    let value = js::replace_with(&BARE_URL, &value, |found| {
        let raw = found.all();
        let url = raw
            .trim_start_matches(['<', '`'])
            .trim_end_matches(['>', '`']);
        let cut = url.trim_end_matches(['.', ',', ';', '!', '?', ')']);
        match recognize_url(cut) {
            Some(reference) => record(&mut references, reference) + &url[cut.len()..],
            None => raw.to_owned(),
        }
    });
    let value = js::replace_with(&SHORTHAND, &value, |found| {
        let display = found.all();
        let identity = format!("shorthand:{display}");
        record(&mut references, Reference::new(display, identity))
    });
    let value = protect_mentions(&value, &mut references);
    let value = protect_paths(&value, &mut references);
    (value, references)
}

js!(MENTION, r"(^|\s)@([^\s,;!?]+)", "gu");
js!(COMMAND_REFERENCE, r"^\w+:[^\/\\:]+$", "u");
js!(
    PASTED,
    r"^(?:image-(?:\d{8}T\d{6}(?:\.\d+)?Z|\d{10,17}|…\d{6}Z)|pasted[\-_]file-.+)\.[\w]+$",
    "iu"
);
js!(PRONOUN, r"\b(?:this|these|it)\b", "iu");

/// Moves meaningful mentions to the referring pronoun, whether they precede or follow it.
fn protect_mentions(value: &str, references: &mut Vec<Reference>) -> String {
    let mut mentions = Vec::new();
    let mut value = js::replace_with(&MENTION, value, |found| {
        let space = found.get(1).unwrap_or_default();
        let token = found.get(2).unwrap_or_default();
        let display = token.strip_suffix('.').unwrap_or(token);
        // Composer skill and command references are instructions, not file identity.
        if js::test(&COMMAND_REFERENCE, display) || js::test(&PASTED, display) {
            return space.to_owned();
        }
        let identity = format!("mention:{display}");
        let marker = record(references, Reference::new(display, identity));
        mentions.push(marker.clone());
        format!("{space}{marker}")
    });
    if !mentions.is_empty() && js::test(&PRONOUN, &value) {
        for marker in &mentions {
            value = value.replacen(marker.as_str(), "", 1);
        }
        if let Some(found) = PRONOUN.find(&value) {
            value.replace_range(found.range(), &mentions.join(" and "));
        }
    }
    value
}

js!(
    PATH,
    r"(?:[A-Za-z]:[\\\/]|(?:~|\.{1,2}|\/)?)(?:[\w.\-]+[\\\/])+[\w.\-]*[\w\-](?::\d+(?::\d+)?)?",
    "gu"
);
js!(LOCATION, r":\d+(?::\d+)?$", "u");

/// Shortens paths to the suffix that tells them apart across the whole prompt.
fn protect_paths(value: &str, references: &mut Vec<Reference>) -> String {
    let mentioned: Vec<usize> = references
        .iter()
        .enumerate()
        .filter(|(_, r)| {
            r.identity.starts_with("mention:")
                && r.display.contains(['\\', '/'])
                && !r.display.ends_with(['\\', '/'])
        })
        .map(|(index, _)| index)
        .collect();
    let mut paths: Vec<String> = Vec::new();
    let found = js::matches(&PATH, value).map(|found| found.all().to_owned());
    for path in found.chain(mentioned.iter().map(|&i| references[i].display.clone())) {
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    let parts: Vec<Vec<String>> = paths
        .iter()
        .map(|path| {
            js::replace(&LOCATION, path, "")
                .split(['\\', '/'])
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .collect();
    let suffix = |segments: &[String], count: usize| {
        segments[segments.len().saturating_sub(count)..].join("/")
    };
    let mut counts: HashMap<String, usize> = HashMap::new();
    for segments in &parts {
        for count in 1..=segments.len().min(3) {
            *counts.entry(suffix(segments, count)).or_default() += 1;
        }
    }
    let displays: HashMap<&str, String> = paths
        .iter()
        .zip(&parts)
        .map(|(path, segments)| {
            let mut count = 1;
            while count < segments.len().min(3)
                && counts.get(&suffix(segments, count)).copied().unwrap_or(0) > 1
            {
                count += 1;
            }
            (path.as_str(), suffix(segments, count))
        })
        .collect();
    for &index in &mentioned {
        if let Some(display) = displays.get(references[index].display.as_str()) {
            references[index].display = display.clone();
        }
    }
    let lines: Vec<String> = value
        .split('\n')
        .map(|line| {
            // Path-only prompts keep the File or Image Review fallback.
            if has_file_reference(line) && is_only_file_reference(line) {
                return line.to_owned();
            }
            js::replace_with(&PATH, line, |found| {
                let path = found.all();
                let display = displays.get(path).map_or(path, String::as_str);
                record(references, Reference::new(display, format!("path:{path}")))
            })
        })
        .collect();
    lines.join("\n")
}
