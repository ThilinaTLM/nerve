//! Ranks every plausible icon of a project. Declared icons outrank guesses from
//! file names, which are scored by icon vocabulary, project name matches,
//! location and variant hints. Git-ignored paths are not the project's identity.

use nerve_compat::path::RealPath as _;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use tokio::io::AsyncReadExt;

use super::declarations::{Declared, parse_json, read_declaration};
use super::image::{extension, icon_mime_type};
use super::vocabulary::*;
use crate::files::{is_inside, resolve};

const MAX_WALK_DEPTH: usize = 5;
const MAX_WALK_DIRECTORIES: usize = 768;
const MAX_WALK_IMAGES: usize = 1_024;
const MAX_DECLARATION_FILES: usize = 64;
const MAX_DECLARATION_BYTES: u64 = 256 * 1024;
const MAX_IGNORED_OUTPUT: u64 = 8 * 1024 * 1024;

pub(super) const DECLARED_SCORE: f64 = 70.0;
const UNUSABLE_SCORE: f64 = -1_000.0;

#[derive(Debug)]
pub struct IconCandidate {
    pub path: String,
    pub score: f64,
}

/// A small non-empty regular file below `root` by its real path.
pub(super) fn read_contained(root: &Path, candidate: &str, max_bytes: u64) -> Option<Vec<u8>> {
    if candidate.is_empty() || Path::new(candidate).is_absolute() || candidate.contains('\0') {
        return None;
    }
    let path = resolve(root, candidate);
    if !is_inside(root, &path) {
        return None;
    }
    let real = path.realpath().ok()?;
    if !is_inside(root, &real) {
        return None;
    }
    let info = std::fs::metadata(&real).ok()?;
    if !info.is_file() || info.len() < 1 || info.len() > max_bytes {
        return None;
    }
    std::fs::read(&real).ok()
}

/// Root-relative ignored paths, directories ending in `/`. Empty outside a work
/// tree or without git, so that discovery still works.
async fn git_ignored_paths(root: &Path) -> HashSet<String> {
    let listed = async {
        let mut command = tokio::process::Command::new("git");
        command
            .args([
                "ls-files",
                "--others",
                "--ignored",
                "--exclude-standard",
                "--directory",
                "-z",
            ])
            .current_dir(root)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let mut child = command.spawn().ok()?;
        let mut output = Vec::new();
        child
            .stdout
            .take()?
            .take(MAX_IGNORED_OUTPUT + 1)
            .read_to_end(&mut output)
            .await
            .ok()?;
        if output.len() as u64 > MAX_IGNORED_OUTPUT {
            return None;
        }
        child.wait().await.ok()?.success().then_some(output)
    };
    let output = tokio::time::timeout(Duration::from_secs(5), listed)
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
    let paths: HashSet<String> = String::from_utf8_lossy(&output)
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect();
    // The whole root is ignored by an enclosing repository: nothing to skip.
    if paths.contains("./") {
        HashSet::new()
    } else {
        paths
    }
}

struct WalkedImage {
    path: String,
    directory: String,
    stem: String,
}

fn stem_of(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[..dot].to_string(),
        _ => name.to_string(),
    }
}

fn walkable(name: &str) -> bool {
    let lower = name.to_lowercase();
    if lower.starts_with('.') {
        return VISIBLE_DOT_DIRECTORIES.contains(&lower.as_str());
    }
    // Build output variants such as `dist-e2e` or `build_release`.
    let variant = ["dist", "build", "out"].iter().any(|output| {
        lower
            .strip_prefix(output)
            .is_some_and(|rest| rest.starts_with(['-', '_', '.']))
    });
    !variant && !SKIPPED_DIRECTORIES.contains(&lower.as_str())
}

fn is_declaration_file(path: &str) -> bool {
    let (directory, name) = path.rsplit_once('/').unwrap_or((".", path));
    let name = name.to_lowercase();
    name.ends_with(".webmanifest")
        || name.ends_with(".desktop")
        || [
            "manifest.json",
            "index.html",
            "app.html",
            "package.json",
            "tauri.conf.json",
            "app.json",
            "app.config.json",
        ]
        .contains(&name.as_str())
        || (name == "contents.json" && directory.to_lowercase().ends_with(".appiconset"))
}

/// Breadth first: the images and the declaration files, shallowest first.
fn walk(root: &Path, ignored: &HashSet<String>) -> (Vec<WalkedImage>, Vec<String>) {
    let mut images = Vec::new();
    let mut declarations: Vec<(String, usize)> = Vec::new();
    let mut queue = VecDeque::from([(String::new(), 0)]);
    let mut visited = 0;
    while visited < MAX_WALK_DIRECTORIES {
        let Some((directory, depth)) = queue.pop_front() else {
            break;
        };
        visited += 1;
        let Ok(found) = std::fs::read_dir(root.join(&directory)) else {
            continue;
        };
        let mut entries: Vec<(String, std::fs::FileType)> = found
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let name = entry.file_name().into_string().ok()?;
                Some((name, entry.file_type().ok()?))
            })
            .collect();
        entries.sort_by(|a, b| nerve_compat::order::locale_compare(&a.0, &b.0));
        for (name, kind) in entries {
            let path = match directory.as_str() {
                "" => name.clone(),
                directory => format!("{directory}/{name}"),
            };
            if kind.is_dir() {
                if depth < MAX_WALK_DEPTH
                    && walkable(&name)
                    && !ignored.contains(&format!("{path}/"))
                {
                    queue.push_back((path, depth + 1));
                }
            } else if kind.is_file() && !ignored.contains(&path) {
                if is_declaration_file(&path) {
                    declarations.push((path, depth));
                } else if icon_mime_type(&name).is_some() && images.len() < MAX_WALK_IMAGES {
                    images.push(WalkedImage {
                        stem: stem_of(&name),
                        path,
                        directory: directory.clone(),
                    });
                }
            }
        }
    }
    declarations.sort_by_key(|(_, depth)| *depth);
    let declarations = declarations.into_iter().map(|(path, _)| path).collect();
    (images, declarations)
}

fn compact(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        .collect()
}

/// The folder name and the names in the manifests, at least three characters.
fn project_names(root: &Path) -> Vec<String> {
    static NAME: LazyLock<Option<Regex>> =
        LazyLock::new(|| Regex::new(r#"(?m)^\s*name\s*=\s*["']([^"']+)["']"#).ok());
    let read = |file: &str| {
        read_contained(root, file, MAX_DECLARATION_BYTES)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    };
    let mut names: Vec<String> = root
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .into_iter()
        .collect();
    let package = read("package.json").and_then(|source| parse_json(&source));
    if let Some(name) = package
        .as_ref()
        .and_then(|package| package.get("name")?.as_str())
    {
        let unscoped = name
            .strip_prefix('@')
            .and_then(|scoped| scoped.split_once('/'))
            .filter(|(scope, _)| !scope.is_empty())
            .map_or(name, |(_, name)| name);
        names.push(unscoped.to_string());
    }
    for manifest in ["Cargo.toml", "pyproject.toml"] {
        if let Some(source) = read(manifest)
            && let Some(found) = NAME.as_ref().and_then(|name| name.captures(&source))
        {
            names.push(found[1].to_string());
        }
    }
    let mut unique: Vec<String> = Vec::new();
    for name in names.iter().map(|name| compact(name)) {
        if name.len() >= 3 && !unique.contains(&name) {
            unique.push(name);
        }
    }
    unique
}

/// Words and numbers of a stem, split at case changes too.
fn tokenize(stem: &str) -> Vec<String> {
    let mut spaced = String::new();
    let mut previous = ' ';
    for c in stem.chars() {
        if previous.is_ascii_lowercase() && c.is_ascii_uppercase() {
            spaced.push(' ');
        }
        spaced.push(c);
        previous = c;
    }
    let mut tokens: Vec<String> = Vec::new();
    let mut digit = None;
    for c in spaced.to_lowercase().chars() {
        let kind = match c {
            'a'..='z' => Some(false),
            '0'..='9' => Some(true),
            _ => None,
        };
        if let Some(kind) = kind {
            match tokens.last_mut() {
                Some(token) if digit == Some(kind) => token.push(c),
                _ => tokens.push(c.to_string()),
            }
        }
        digit = kind;
    }
    tokens
}

fn vocabulary_score(stem: &str, tokens: &[String]) -> f64 {
    let has = |word: &str| tokens.iter().any(|token| token == word);
    if stem.contains("appletouchicon") {
        45.0
    } else if stem.contains("appicon") || has("launcher") {
        42.0
    } else if has("favicon") {
        40.0
    } else if has("icon") {
        34.0
    } else if has("logo") || has("logomark") {
        28.0
    } else if has("brand") || has("mark") {
        18.0
    } else {
        0.0
    }
}

struct NameScore {
    qualifies: bool,
    score: f64,
    /// Tokens that neither describe an icon nor name the project.
    extras: usize,
}

fn score_name(stem: &str, names: &[String]) -> NameScore {
    let compact_stem = compact(stem);
    if TEMPLATE_STEMS.contains(&compact_stem.as_str()) {
        return NameScore {
            qualifies: false,
            score: UNUSABLE_SCORE,
            extras: 0,
        };
    }
    let tokens = tokenize(stem);
    let mut score = 0.0;
    // The longest matching name; of equal lengths the first.
    let mut project: Option<&String> = None;
    for name in names.iter().filter(|name| compact_stem.contains(*name)) {
        if project.is_none_or(|held| name.len() > held.len()) {
            project = Some(name);
        }
    }
    let mut name_end = 0;
    let mut qualifies = false;
    if let Some(name) = project {
        score += 30.0;
        qualifies = true;
        name_end = compact_stem.find(name.as_str()).unwrap_or_default() + name.len();
    }
    let vocabulary = vocabulary_score(&compact_stem, &tokens);
    if vocabulary > 0.0 {
        score += vocabulary;
        qualifies = true;
    }
    if !qualifies {
        return NameScore {
            qualifies,
            score: 0.0,
            extras: 0,
        };
    }
    // Tokens before a matched name are reverse-DNS or organization prefixes;
    // tokens of the name itself are not variants.
    let (mut extras, mut foreign, mut offset) = (0, 0.0f64, 0);
    for token in &tokens {
        let start = compact_stem
            .get(offset..)
            .and_then(|rest| rest.find(token.as_str()))
            .map(|at| at + offset);
        if let Some(start) = start {
            offset = start + token.len();
        }
        if let Some(name) = project
            && (start.is_none_or(|start| start < name_end) || name.contains(token.as_str()))
        {
            continue;
        }
        let word = token.as_str();
        if NEUTRAL_TOKENS.contains(&word) {
            continue;
        }
        if word.bytes().all(|byte| byte.is_ascii_digit()) {
            let size: f64 = word.parse().unwrap_or(f64::INFINITY);
            if size <= 4.0 {
                continue; // @2x scale suffixes
            }
            if size < 32.0 {
                score -= 10.0;
            } else if size >= 64.0 {
                score += 3.0;
            }
            continue;
        }
        extras += 1;
        if THIRD_PARTY_TOKENS.contains(&word) {
            score -= 30.0;
        } else if VARIANT_TOKENS.contains(&word) {
            score -= 12.0;
        } else if THEME_TOKENS.contains(&word) {
            score -= 3.0;
        } else {
            foreign += 6.0;
        }
    }
    score -= foreign.min(18.0);
    if PLAIN_ICON_STEMS.contains(&compact_stem.as_str()) {
        extras = 0;
    }
    NameScore {
        qualifies,
        score,
        extras,
    }
}

fn directory_score(path: &str) -> f64 {
    let lower = path.to_lowercase();
    let mut segments: Vec<&str> = lower.split('/').collect();
    segments.pop();
    let any = |words: &[&str]| segments.iter().any(|segment| words.contains(segment));
    let mut score = -3.0 * segments.len() as f64;
    if any(PENALIZED_DIRECTORIES) {
        score -= 25.0;
    }
    if any(BRAND_DIRECTORIES) {
        score += 10.0;
    }
    if segments
        .iter()
        .any(|segment| segment.ends_with(".appiconset"))
    {
        score += 10.0;
    }
    if any(ICON_DIRECTORIES) {
        score += 4.0;
    }
    score
}

fn format_score(path: &str) -> f64 {
    match extension(path).as_str() {
        "svg" => 6.0,
        "png" => 4.0,
        "webp" => 3.0,
        "ico" => -2.0,
        _ => 0.0,
    }
}

/// Everything that reads the tree, given the ignored paths.
fn rank(root: &Path, ignored: &HashSet<String>) -> Vec<IconCandidate> {
    let (images, declarations) = walk(root, ignored);
    let names = project_names(root);
    let mut declared = Declared::default();
    for file in declarations.iter().take(MAX_DECLARATION_FILES) {
        if let Some(bytes) = read_contained(root, file, MAX_DECLARATION_BYTES) {
            read_declaration(file, &String::from_utf8_lossy(&bytes), &mut declared);
        }
    }
    let qualifying: Vec<(&WalkedImage, NameScore)> = images
        .iter()
        .map(|image| (image, score_name(&image.stem, &names)))
        .filter(|(image, name)| name.qualifies || declared.stems.contains(&image.stem))
        .collect();
    // Folders holding many icon-like files are UI icon sets, not branding.
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for (image, _) in &qualifying {
        *counts.entry(image.directory.as_str()).or_default() += 1;
    }
    let mut scores: indexmap::IndexMap<String, f64> = indexmap::IndexMap::new();
    for (image, name) in &qualifying {
        let mut score = name.score + directory_score(&image.path) + format_score(&image.path);
        if declared.stems.contains(&image.stem) {
            score += DECLARED_SCORE;
        }
        if counts
            .get(image.directory.as_str())
            .is_some_and(|c| *c >= 6)
            && name.extras > 0
        {
            score -= 10.0;
        }
        scores.insert(image.path.clone(), score);
    }
    for (path, bonus) in &declared.paths {
        let name = score_name(&stem_of(path), &names);
        // Declared files may have arbitrary names; only templates are vetoed.
        let name_score = if name.score == UNUSABLE_SCORE {
            UNUSABLE_SCORE
        } else {
            name.score.max(0.0)
        };
        let score = bonus + name_score + directory_score(path) + format_score(path);
        let held = scores.entry(path.clone()).or_insert(score);
        *held = held.max(score);
    }
    let mut ranked: Vec<IconCandidate> = scores
        .into_iter()
        .filter(|(_, score)| *score > UNUSABLE_SCORE / 2.0)
        .map(|(path, score)| IconCandidate { path, score })
        .collect();
    ranked.sort_by(|left, right| {
        right
            .score
            .total_cmp(&left.score)
            .then_with(|| {
                left.path
                    .split('/')
                    .count()
                    .cmp(&right.path.split('/').count())
            })
            .then_with(|| nerve_compat::order::locale_compare(&left.path, &right.path))
    });
    ranked
}

/// All candidates of the project at `root` (a real path), best first. Paths are
/// relative to it, with `/`.
pub async fn rank_icon_candidates(root: PathBuf) -> Vec<IconCandidate> {
    let ignored = git_ignored_paths(&root).await;
    tokio::task::spawn_blocking(move || rank(&root, &ignored))
        .await
        .unwrap_or_default()
}
