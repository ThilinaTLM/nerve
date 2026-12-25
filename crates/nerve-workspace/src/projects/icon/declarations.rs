//! Icons a project declares: web manifests, HTML links, extension, Tauri,
//! Electron, Expo, Xcode and Linux desktop metadata.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

use super::image::icon_mime_type;

const WEB_ROOTS: [&str; 2] = ["public", "static"];

/// Where declarations put what they find.
#[derive(Default)]
pub(super) struct Declared {
    /// Path to bonus, in the order first declared.
    pub paths: indexmap::IndexMap<String, f64>,
    /// Theme icon names, resolved by the stems of found files.
    pub stems: std::collections::HashSet<String>,
}

impl Declared {
    fn add(&mut self, path: Option<String>, bonus: f64) {
        const DECLARED_SCORE: f64 = super::discovery::DECLARED_SCORE;
        let Some(path) = path.filter(|path| icon_mime_type(path).is_some()) else {
            return;
        };
        let score = DECLARED_SCORE + bonus;
        let held = self.paths.entry(path).or_insert(score);
        *held = held.max(score);
    }
}

fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub(super) fn parse_json(source: &str) -> Option<Map<String, Value>> {
    match nerve_compat::json::parse(source).ok()? {
        Value::Object(object) => Some(object),
        _ => None,
    }
}

/// `path.posix.normalize` of the two joined, refusing what leaves the root.
fn join_path(directory: &str, path: &str) -> Option<String> {
    if path.starts_with('/') || path.contains('\0') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in directory.split('/').chain(path.split('/')) {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    let mut joined = parts.join("/");
    let trailing = if path.is_empty() { directory } else { path };
    if !joined.is_empty() && trailing.ends_with('/') {
        joined.push('/');
    }
    (!joined.is_empty() && !joined.starts_with("..")).then_some(joined)
}

fn is_web_manifest(name: &str) -> bool {
    name.ends_with(".webmanifest") || name == "manifest.json"
}

fn nested_in_web_root(directory: &str) -> bool {
    let lower = directory.to_lowercase();
    let segments: Vec<&str> = lower.split('/').collect();
    segments[..segments.len() - 1]
        .iter()
        .any(|segment| WEB_ROOTS.contains(segment))
}

fn size_bonus(size: f64) -> f64 {
    if size.is_infinite() {
        6.0
    } else if size <= 0.0 {
        0.0
    } else if size < 32.0 {
        -10.0
    } else if size >= 180.0 {
        6.0
    } else if size >= 64.0 {
        4.0
    } else {
        0.0
    }
}

macro_rules! regex {
    ($pattern:literal) => {{
        static CELL: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new($pattern).ok());
        CELL.as_ref()
    }};
}

/// The largest square of a `sizes` attribute; `any` beats all.
fn size_from_sizes(sizes: Option<&str>) -> f64 {
    let mut largest: f64 = 0.0;
    let Some(sizes) = sizes else { return largest };
    for size in sizes.to_lowercase().split_whitespace() {
        if size == "any" {
            return f64::INFINITY;
        }
        let captures = regex!(r"^([0-9]+(?:\.[0-9]+)?)x([0-9]+(?:\.[0-9]+)?)$")
            .and_then(|regex| regex.captures(size));
        if let Some(captures) = captures
            && captures[1] == captures[2]
        {
            largest = largest.max(captures[1].parse().unwrap_or(0.0));
        }
    }
    largest
}

/// `32x32@2x` in a file name: 64.
fn size_from_name(path: &str) -> f64 {
    let name = base_name(path).as_bytes();
    let digits = |from: usize| {
        name[from..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count()
    };
    for start in 0..name.len() {
        let length = digits(start);
        let cross = start + length;
        if length == 0 || name.get(cross) != Some(&b'x') {
            continue;
        }
        let side = &name[start..cross];
        let rest = &name[cross + 1..];
        if !rest.starts_with(side) {
            continue;
        }
        let number: f64 = String::from_utf8_lossy(side).parse().unwrap_or(0.0);
        let scale = match rest[side.len()..] {
            [b'@', digit, b'x', ..] if digit.is_ascii_digit() => f64::from(digit - b'0'),
            _ => 1.0,
        };
        return number * scale;
    }
    0.0
}

fn scale_of(scale: Option<&Value>) -> f64 {
    let value = match scale.and_then(Value::as_str) {
        Some(text) => {
            let text = text.trim_start();
            let end = text
                .find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-' && c != '+')
                .unwrap_or(text.len());
            text[..end].parse().unwrap_or(f64::NAN)
        }
        None => 1.0,
    };
    if value.is_finite() && value > 0.0 {
        value
    } else {
        1.0
    }
}

fn records(value: Option<&Value>) -> Vec<&Map<String, Value>> {
    value
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_object).collect())
        .unwrap_or_default()
}

fn text<'a>(object: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    object.get(key).and_then(Value::as_str)
}

/// The paths an href or manifest `src` could mean on a development server.
fn resolve_web_path(directory: &str, href: &str, web_roots: Option<Vec<String>>) -> Vec<String> {
    let clean = href.split(['?', '#']).next().unwrap_or_default();
    let clean = clean.replace('\\', "/");
    let template = clean.contains(['%', '{', '}', '$', '\0']);
    let url = regex!(r"(?i)^[a-z][a-z0-9+.-]*:").is_some_and(|regex| regex.is_match(&clean));
    if clean.is_empty() || template || url || clean.starts_with("//") {
        return Vec::new();
    }
    let Some(absolute) = clean.strip_prefix('/') else {
        return join_path(directory, &clean).into_iter().collect();
    };
    let in_web_root = WEB_ROOTS
        .iter()
        .any(|root| directory == *root || directory.ends_with(&format!("/{root}")));
    let roots = web_roots.unwrap_or_else(|| {
        if in_web_root {
            vec![directory.to_string()]
        } else {
            WEB_ROOTS
                .iter()
                .map(|root| join_path(directory, root).unwrap_or_else(|| (*root).to_string()))
                .chain([directory.to_string()])
                .collect()
        }
    });
    roots
        .iter()
        .filter_map(|root| join_path(root, absolute))
        .collect()
}

fn manifest_icons(directory: &str, json: &Map<String, Value>, declared: &mut Declared) {
    let mut add = |src: Option<&str>, size: f64, purpose: Option<&str>, index: usize| {
        let Some(src) = src else { return };
        let penalty = match purpose {
            Some(purpose) if !purpose.split_whitespace().any(|word| word == "any") => -8.0,
            _ => 0.0,
        };
        for path in resolve_web_path(directory, src, None) {
            declared.add(
                Some(path),
                size_bonus(size) + penalty - index as f64 * 0.01,
            );
        }
    };
    // Web app manifests use an array; browser extensions map sizes to paths.
    for (index, icon) in records(json.get("icons")).into_iter().enumerate() {
        add(
            text(icon, "src"),
            size_from_sizes(text(icon, "sizes")),
            text(icon, "purpose"),
            index,
        );
    }
    let default_icon = |key: &str| {
        json.get(key)
            .and_then(Value::as_object)
            .and_then(|action| action.get("default_icon"))
    };
    for icons in [
        json.get("icons"),
        default_icon("action"),
        default_icon("browser_action"),
    ] {
        match icons {
            Some(Value::String(src)) => add(Some(src), 0.0, None, 0),
            Some(Value::Object(sizes)) => {
                for (size, src) in sizes {
                    let size = size.trim().parse().unwrap_or(0.0);
                    add(src.as_str(), size, None, 0);
                }
            }
            _ => {}
        }
    }
}

fn html_attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let pattern = match name {
        "rel" => regex!(r#"(?i)\srel\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))"#),
        "href" => regex!(r#"(?i)\shref\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))"#),
        _ => regex!(r#"(?i)\ssizes\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))"#),
    };
    let captures = pattern?.captures(tag)?;
    (1..=3)
        .find_map(|group| captures.get(group))
        .map(|found| found.as_str())
}

fn html_icons(directory: &str, name: &str, source: &str, declared: &mut Declared) {
    let Some(links) = regex!(r"(?i)<link\b[^>]*>") else {
        return;
    };
    for tag in links.find_iter(source).map(|found| found.as_str()) {
        let rel = html_attribute(tag, "rel").unwrap_or_default().to_lowercase();
        let rel: Vec<&str> = rel.split_whitespace().collect();
        if rel.contains(&"mask-icon") {
            continue;
        }
        let touch = rel.contains(&"apple-touch-icon");
        if !touch && !rel.contains(&"icon") {
            continue;
        }
        let Some(mut href) = html_attribute(tag, "href").filter(|href| !href.is_empty()) else {
            continue;
        };
        // SvelteKit serves `%sveltekit.assets%` from `static/` beside `src/`.
        let mut roots = None;
        if let Some(rest) = href.strip_prefix("%sveltekit.assets%") {
            roots = Some(vec![
                join_path(directory, "../static").unwrap_or_else(|| "static".into()),
            ]);
            href = rest;
        } else if let Some(rest) = href.strip_prefix("%PUBLIC_URL%") {
            roots = Some(vec![directory.to_string()]);
            href = rest;
        }
        let bonus = size_bonus(size_from_sizes(html_attribute(tag, "sizes")))
            + if touch { 2.0 } else { 0.0 }
            + if name == "index.html" { 1.0 } else { 0.0 };
        for path in resolve_web_path(directory, href, roots) {
            declared.add(Some(path), bonus);
        }
    }
}

/// VS Code extensions declare `icon`; electron-builder uses `build.icon` and
/// otherwise looks in its `build/` resources directory.
fn package_icons(directory: &str, json: &Map<String, Value>, declared: &mut Declared) {
    if let Some(icon) = text(json, "icon") {
        declared.add(join_path(directory, icon), 0.0);
    }
    let Some(build) = json.get("build").and_then(Value::as_object) else {
        return;
    };
    if let Some(icon) = text(build, "icon").filter(|icon| !icon.is_empty()) {
        for base in [Some(directory.to_string()), join_path(directory, "build")] {
            let Some(path) = join_path(base.as_deref().unwrap_or_default(), icon) else {
                continue;
            };
            if icon_mime_type(&path).is_some() {
                declared.add(Some(path), 0.0);
            } else {
                for extension in [".png", ".svg"] {
                    declared.add(Some(format!("{path}{extension}")), 0.0);
                }
            }
        }
    }
    for fallback in ["build/icon.png", "build/icon.svg"] {
        declared.add(join_path(directory, fallback), -10.0);
    }
}

fn desktop_entry(directory: &str, source: &str, declared: &mut Declared) {
    let icon = regex!(r"(?m)^Icon\s*=\s*(.+?)\s*$")
        .and_then(|regex| regex.captures(source))
        .and_then(|captures| captures.get(1))
        .map(|found| found.as_str());
    let Some(icon) = icon.filter(|icon| !icon.starts_with('/')) else {
        return;
    };
    if icon.contains('/') || icon_mime_type(icon).is_some() {
        declared.add(join_path(directory, icon), 0.0);
    } else {
        declared.stems.insert(icon.to_string());
    }
}

pub(super) fn read_declaration(file: &str, source: &str, declared: &mut Declared) {
    let name = base_name(file).to_lowercase();
    let directory = file.rsplit_once('/').map_or("", |(directory, _)| directory);
    if (name.ends_with(".html") || is_web_manifest(&name)) && nested_in_web_root(directory) {
        // Pages in a subfolder of a web root are sub-pages or embedded apps.
        return;
    }
    if name.ends_with(".html") {
        return html_icons(directory, &name, source, declared);
    }
    if name.ends_with(".desktop") {
        return desktop_entry(directory, source, declared);
    }
    let Some(json) = parse_json(source) else {
        return;
    };
    if is_web_manifest(&name) {
        manifest_icons(directory, &json, declared);
    } else if name == "package.json" {
        package_icons(directory, &json, declared);
    } else if name == "tauri.conf.json" {
        let bundle = json.get("bundle").and_then(Value::as_object).or_else(|| {
            json.get("tauri")
                .and_then(Value::as_object)?
                .get("bundle")
                .and_then(Value::as_object)
        });
        let icons = bundle
            .and_then(|bundle| bundle.get("icon"))
            .and_then(Value::as_array);
        for icon in icons.into_iter().flatten().filter_map(Value::as_str) {
            declared.add(join_path(directory, icon), size_bonus(size_from_name(icon)));
        }
    } else if name == "app.json" || name == "app.config.json" {
        let expo = json
            .get("expo")
            .and_then(Value::as_object)
            .and_then(|expo| expo.get("icon"))
            .filter(|icon| !icon.is_null());
        if let Some(icon) = expo.or_else(|| json.get("icon")).and_then(Value::as_str) {
            declared.add(join_path(directory, icon), 0.0);
        }
    } else if name == "contents.json" {
        for image in records(json.get("images")) {
            let Some(filename) = text(image, "filename") else {
                continue;
            };
            let size = size_from_sizes(text(image, "size")) * scale_of(image.get("scale"));
            declared.add(join_path(directory, filename), size_bonus(size));
        }
    }
}
