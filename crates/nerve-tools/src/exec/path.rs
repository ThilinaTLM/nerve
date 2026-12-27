//! How the path arguments of tools are read: the spelling models use, and the resolution
//! that both permission targets and the file tools apply.

use std::path::{Component, Path, PathBuf};

use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

use crate::ToolError;

/// `\u{a0}`, figure space and narrow no-break space become plain spaces.
fn plain_spaces(text: &str) -> String {
    text.replace(['\u{a0}', '\u{2007}', '\u{202f}'], " ")
}

fn home_dir() -> PathBuf {
    std::env::home_dir().unwrap_or_default()
}

/// Trims, normalizes to NFC, drops a leading `@` and expands `~`.
pub fn expand_input(input: &str) -> String {
    let trimmed = plain_spaces(nerve_compat::text::trim(input));
    let path = nerve_compat::text::nfc(&trimmed);
    let path = path.strip_prefix('@').unwrap_or(&path);
    if path == "~" {
        return home_dir().to_string_lossy().into_owned();
    }
    match path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        Some(rest) => resolve(&home_dir(), rest).to_string_lossy().into_owned(),
        None => path.to_owned(),
    }
}

/// `path.resolve(base, path)`: absolute, without `.`, `..` and trailing separators.
/// `base` must be absolute.
pub fn resolve(base: &Path, path: &str) -> PathBuf {
    let mut resolved = PathBuf::new();
    for component in base.join(path).components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                resolved.pop();
            }
            other => resolved.push(other),
        }
    }
    resolved
}

/// `file://` URLs become paths; a malformed one stays as written.
fn from_file_url(path: &str) -> Option<String> {
    if !path.get(..7)?.eq_ignore_ascii_case("file://") {
        return None;
    }
    let url = nerve_net::Url::parse(path).ok()?;
    Some(url.to_file_path().ok()?.to_string_lossy().into_owned())
}

/// The file a path argument names, relative to `cwd`.
pub fn resolve_tool_path(cwd: &Path, input: &str) -> PathBuf {
    let expanded = expand_input(input);
    let mut path = nerve_compat::text::trim(&expanded).to_owned();
    if let Some(native) = from_file_url(&path) {
        path = native;
    }
    if cfg!(windows) {
        path = git_bash_path(&path, &std::env::temp_dir()).unwrap_or(path);
    }
    resolve(cwd, &path)
}

/// External path syntax (a `file://` URL, a Git Bash or WSL path) as a native path, without
/// the clean-up and `~` of tool path arguments.
pub fn resolve_native_path(base: &Path, input: &str) -> PathBuf {
    let mut path = nerve_compat::text::trim(input).to_owned();
    if let Some(native) = from_file_url(&path) {
        path = native;
    }
    if cfg!(windows) {
        path = git_bash_path(&path, &std::env::temp_dir()).unwrap_or(path);
    }
    resolve(base, &path)
}

/// A path of Git Bash or WSL as Windows names it: a drive, or `/tmp`, which Git Bash
/// mounts on the user's temporary folder `temp`.
pub(super) fn git_bash_path(path: &str, temp: &Path) -> Option<String> {
    if let Some(rest) = path.strip_prefix("/tmp")
        && (rest.is_empty() || rest.starts_with('/'))
    {
        let temp = temp.to_string_lossy();
        return Some(format!("{}{rest}", temp.trim_end_matches(['\\', '/'])));
    }
    windows_drive(path)
}

/// `/c/x` and `/mnt/c/x` of Git Bash and WSL name the drive `C:`.
fn windows_drive(path: &str) -> Option<String> {
    let rest = path.strip_prefix('/')?;
    let rest = rest.strip_prefix("mnt/").unwrap_or(rest);
    let mut chars = rest.chars();
    let drive = chars.next().filter(char::is_ascii_alphabetic)?;
    let rest = chars.as_str();
    let rest = match rest.strip_prefix('/') {
        Some(rest) => rest,
        None if rest.is_empty() => rest,
        None => return None,
    };
    Some(format!("{}:/{rest}", drive.to_ascii_uppercase()))
}

/// The real path of the deepest existing ancestor, with the missing tail appended.
pub fn existing_realpath(path: &Path) -> std::io::Result<PathBuf> {
    let mut missing = Vec::new();
    let mut current = path;
    loop {
        match nerve_compat::path::realpath(current) {
            Ok(mut real) => {
                real.extend(missing.iter().rev());
                return Ok(real);
            }
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) =>
            {
                let (Some(parent), Some(name)) = (current.parent(), current.file_name()) else {
                    return Err(error);
                };
                missing.push(name);
                current = parent;
            }
            Err(error) => return Err(error),
        }
    }
}

/// The path argument of a tool that names one file.
pub fn require(cwd: &Path, value: &Value) -> Result<PathBuf, ToolError> {
    match value.as_str() {
        Some(path) if !nerve_compat::text::trim(path).is_empty() => {
            Ok(resolve_tool_path(cwd, path))
        }
        _ => Err(ToolError::message(
            "Tool argument 'path' must be a non-empty string.",
        )),
    }
}

/// ` AM` or ` PM` before an optional extension, with `from` replaced by `to`.
fn swap_day_half(value: &str, from: char, to: char) -> String {
    let stem_end = match value.rfind('.') {
        Some(dot) if dot + 1 < value.len() && !value[dot + 1..].contains('/') => dot,
        _ => value.len(),
    };
    // With and without the extension, as the optional group of the pattern allows.
    for end in [stem_end, value.len()] {
        let stem = &value[..end];
        if let Some(head) = stem
            .strip_suffix("AM")
            .or_else(|| stem.strip_suffix("PM"))
            .and_then(|head| head.strip_suffix(from))
        {
            return format!("{head}{to}{}", &value[head.len() + from.len_utf8()..]);
        }
    }
    value.to_owned()
}

/// Spellings of a path that a model may have meant: other Unicode forms, spaces and quotes.
fn read_candidates(path: &str) -> Vec<String> {
    fn add(list: &mut Vec<String>, value: String) {
        if !list.contains(&value) {
            list.push(value);
        }
    }
    let mut variants = vec![path.to_owned()];
    add(&mut variants, path.nfc().collect());
    add(&mut variants, path.nfd().collect());
    for value in variants.clone() {
        add(&mut variants, plain_spaces(&value));
    }
    // macOS screenshots sometimes use narrow no-break spaces before AM/PM.
    for value in variants.clone() {
        add(&mut variants, swap_day_half(&value, ' ', '\u{202f}'));
        add(&mut variants, swap_day_half(&value, '\u{202f}', ' '));
        add(&mut variants, value.replace(['’', '‘'], "'"));
        add(&mut variants, value.replace('\'', "’"));
    }
    variants
}

/// The first spelling that exists, else the path as written.
pub fn resolve_read_path(cwd: &Path, value: &Value) -> Result<PathBuf, ToolError> {
    let initial = require(cwd, value)?;
    let found = read_candidates(&initial.to_string_lossy())
        .into_iter()
        .find(|candidate| std::fs::metadata(candidate).is_ok());
    Ok(found.map_or(initial, PathBuf::from))
}

const LISTING_CAP: usize = 30;

/// `path not found`, with `with_listing` also what the nearest existing directory contains.
pub fn not_found_message(input: &Value, resolved: &Path, with_listing: bool) -> String {
    let label = match input.as_str() {
        Some(input) => nerve_compat::text::trim(input).to_owned(),
        None => resolved.to_string_lossy().into_owned(),
    };
    let head = format!("path not found: {label}");
    match with_listing
        .then(|| nearest_listing(&label, resolved))
        .flatten()
    {
        Some(listing) => format!("{head}\n{listing}"),
        None => head,
    }
}

fn nearest_listing(label: &str, resolved: &Path) -> Option<String> {
    let mut dir = resolved;
    let mut climbed = 0;
    let missing = loop {
        let parent = dir.parent()?;
        let missing = dir.file_name()?.to_string_lossy().into_owned();
        dir = parent;
        climbed += 1;
        if dir.is_dir() {
            break missing;
        }
    };
    let mut names = Vec::new();
    for entry in std::fs::read_dir(dir).ok()? {
        let entry = entry.ok()?;
        let mut name = entry.file_name().to_string_lossy().into_owned();
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            name.push('/');
        }
        names.push(name);
    }
    let shared = |name: &str| {
        name.encode_utf16()
            .zip(missing.encode_utf16())
            .take_while(|(a, b)| a == b)
            .count()
    };
    names.sort_by(|a, b| {
        shared(b)
            .cmp(&shared(a))
            .then_with(|| nerve_compat::order::locale_compare(a, b))
    });
    let more = match names.len().checked_sub(LISTING_CAP) {
        Some(more) if more > 0 => format!(" … {more} more"),
        _ => String::new(),
    };
    names.truncate(LISTING_CAP);
    let mut shown = names.join(" ");
    if shown.is_empty() {
        shown = "(empty)".to_owned();
    }
    Some(format!(
        "Nearest existing directory {} contains: {shown}{more}",
        display_ancestor(label, dir, climbed)
    ))
}

/// The ancestor spelled the way the model spelled the path (relative stays relative).
fn display_ancestor(label: &str, dir: &Path, climbed: usize) -> String {
    let path = label.strip_prefix('@').unwrap_or(label);
    let path = path.trim_end_matches(['/', '\\']);
    let separators: Vec<usize> = path.match_indices(['/', '\\']).map(|(i, _)| i).collect();
    if separators.len() >= climbed {
        if let Some(&end) = separators.get(separators.len() - climbed)
            && end > 0
        {
            return path[..=end].to_owned();
        }
    } else if !Path::new(path).is_absolute() && !path.starts_with('~') {
        return "./".to_owned();
    }
    let dir = dir.to_string_lossy();
    if dir.ends_with(['/', '\\']) {
        dir.into_owned()
    } else {
        format!("{dir}{}", std::path::MAIN_SEPARATOR)
    }
}
