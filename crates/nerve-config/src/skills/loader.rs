//! Loading skills from directories. Port of the harness `skills/loader.ts`.

use std::path::{Path, PathBuf};

use saphyr::LoadableYamlNode;

use super::ignore::{IGNORE_FILE_NAMES, IgnoreRules};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skill {
    pub name: String,
    pub description: String,
    /// The body after the frontmatter.
    pub content: String,
    pub file_path: PathBuf,
    pub disable_model_invocation: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// The skill or folder did not load.
    Error,
    /// It loaded, with metadata that breaks a rule.
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub level: Level,
    /// `file-info-failed`, `list-failed`, `read-failed`, `parse-failed` or `invalid-metadata`.
    pub code: &'static str,
    pub message: String,
    pub path: PathBuf,
}

#[derive(Debug, Default)]
pub struct Loaded {
    pub skills: Vec<Skill>,
    pub diagnostics: Vec<Diagnostic>,
}

impl Loaded {
    fn report(&mut self, level: Level, code: &'static str, message: impl ToString, path: &Path) {
        self.diagnostics.push(Diagnostic {
            level,
            code,
            message: message.to_string(),
            path: path.to_path_buf(),
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    File,
    Directory,
}

/// What a path is after following links; `None` for a missing or other one.
fn resolve_kind(path: &Path, out: &mut Loaded) -> Option<Kind> {
    match std::fs::metadata(path) {
        Ok(data) if data.is_file() => Some(Kind::File),
        Ok(data) if data.is_dir() => Some(Kind::Directory),
        Ok(_) => None,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => {
            out.report(Level::Error, "file-info-failed", error, path);
            None
        }
    }
}

/// `/`-separated path of `path` below `root`.
fn relative(root: &Path, path: &Path) -> String {
    let local = path.strip_prefix(root).unwrap_or(path);
    let parts: Vec<_> = local
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect();
    parts.join("/")
}

/// Loads `SKILL.md` directories recursively and root `.md` files. Missing inputs are skipped.
/// Blocking file work.
pub fn load_skills(dirs: &[PathBuf]) -> Loaded {
    let mut out = Loaded::default();
    for dir in dirs {
        if resolve_kind(dir, &mut out) == Some(Kind::Directory) {
            load_dir(dir, true, &mut IgnoreRules::default(), dir, &mut out);
        }
    }
    out
}

fn add_ignore_rules(rules: &mut IgnoreRules, dir: &Path, root: &Path, out: &mut Loaded) {
    let local = relative(root, dir);
    let prefix = if local.is_empty() {
        local
    } else {
        format!("{local}/")
    };
    for name in IGNORE_FILE_NAMES {
        let path = dir.join(name);
        match std::fs::symlink_metadata(&path) {
            Ok(data) if data.is_file() => {}
            Ok(_) => continue,
            Err(error) => {
                if error.kind() != std::io::ErrorKind::NotFound {
                    out.report(Level::Warning, "file-info-failed", error, &path);
                }
                continue;
            }
        }
        match std::fs::read(&path) {
            Ok(bytes) => rules.add(&nerve_compat::text::decode_utf8(&bytes), &prefix),
            Err(error) => out.report(Level::Warning, "read-failed", error, &path),
        }
    }
}

fn load_dir(dir: &Path, root_files: bool, rules: &mut IgnoreRules, root: &Path, out: &mut Loaded) {
    add_ignore_rules(rules, dir, root, out);
    let entries: std::io::Result<Vec<_>> = std::fs::read_dir(dir).and_then(|entries| {
        entries
            .map(|entry| entry.map(|entry| entry.file_name()))
            .collect()
    });
    let mut names: Vec<(String, PathBuf)> = match entries {
        Ok(entries) => entries
            .into_iter()
            .map(|name| (name.to_string_lossy().into_owned(), dir.join(&name)))
            .collect(),
        Err(error) => {
            out.report(Level::Error, "list-failed", error, dir);
            return;
        }
    };
    // A directory with `SKILL.md` is one skill and is not descended.
    if let Some((_, path)) = names.iter().find(|(name, _)| name == "SKILL.md")
        && resolve_kind(path, out) == Some(Kind::File)
        && !rules.ignores(&relative(root, path))
    {
        load_file(path, out);
        return;
    }
    names.sort_by(|a, b| nerve_compat::order::locale_compare(&a.0, &b.0));
    for (name, path) in names {
        if name.starts_with('.') || name == "node_modules" {
            continue;
        }
        let Some(kind) = resolve_kind(&path, out) else {
            continue;
        };
        let mut local = relative(root, &path);
        if kind == Kind::Directory {
            local.push('/');
        }
        if rules.ignores(&local) {
            continue;
        }
        match kind {
            Kind::Directory => load_dir(&path, false, rules, root, out),
            Kind::File if root_files && name.ends_with(".md") => load_file(&path, out),
            Kind::File => {}
        }
    }
}

/// The frontmatter fields a skill uses.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Frontmatter {
    pub name: Option<String>,
    pub description: Option<String>,
    pub disable_model_invocation: bool,
}

/// Splits a file into its frontmatter and trimmed body; no block means empty frontmatter.
pub fn parse_frontmatter(content: &str) -> Result<(Frontmatter, String), String> {
    let normalized = content.replace("\r\n", "\n").replace('\r', "\n");
    let end = normalized
        .starts_with("---")
        .then(|| normalized[3..].find("\n---").map(|at| at + 3))
        .flatten();
    let Some(end) = end else {
        return Ok((Frontmatter::default(), normalized));
    };
    let yaml = normalized.get(4..end).unwrap_or_default();
    let body = nerve_compat::text::trim(&normalized[end + 4..]).to_owned();
    let documents = saphyr::Yaml::load_from_str(yaml).map_err(|error| error.to_string())?;
    if documents.len() > 1 {
        return Err("Source contains multiple documents".to_owned());
    }
    let Some(document) = documents.first() else {
        return Ok((Frontmatter::default(), body));
    };
    let field = |name: &str| document.as_mapping_get(name);
    let text = |name: &str| field(name).and_then(|value| value.as_str().map(str::to_owned));
    let frontmatter = Frontmatter {
        name: text("name"),
        description: text("description"),
        disable_model_invocation: field("disable-model-invocation")
            .and_then(|value| value.as_bool())
            == Some(true),
    };
    Ok((frontmatter, body))
}

pub fn validate_name(name: &str, parent: &str) -> Vec<String> {
    let mut errors = Vec::new();
    if name != parent {
        errors.push(format!(
            "name \"{name}\" does not match parent directory \"{parent}\""
        ));
    }
    let length = nerve_compat::utf16::len(name);
    if length > 64 {
        errors.push(format!("name exceeds 64 characters ({length})"));
    }
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        errors.push(
            "name contains invalid characters (must be lowercase a-z, 0-9, hyphens only)"
                .to_owned(),
        );
    }
    if name.starts_with('-') || name.ends_with('-') {
        errors.push("name must not start or end with a hyphen".to_owned());
    }
    if name.contains("--") {
        errors.push("name must not contain consecutive hyphens".to_owned());
    }
    errors
}

pub fn validate_description(description: Option<&str>) -> Option<String> {
    let description = description.unwrap_or_default();
    if nerve_compat::text::trim(description).is_empty() {
        return Some("description is required".to_owned());
    }
    let length = nerve_compat::utf16::len(description);
    (length > 1024).then(|| format!("description exceeds 1024 characters ({length})"))
}

fn load_file(path: &Path, out: &mut Loaded) {
    let content = match std::fs::read(path) {
        Ok(bytes) => nerve_compat::text::decode_utf8(&bytes).into_owned(),
        Err(error) => return out.report(Level::Error, "read-failed", error, path),
    };
    let (frontmatter, body) = match parse_frontmatter(&content) {
        Ok(parsed) => parsed,
        Err(error) => return out.report(Level::Error, "parse-failed", error, path),
    };
    let parent = path
        .parent()
        .and_then(Path::file_name)
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let description = frontmatter.description.unwrap_or_default();
    let missing = nerve_compat::text::trim(&description).is_empty();
    if let Some(error) = validate_description(Some(&description)) {
        let level = if missing {
            Level::Error
        } else {
            Level::Warning
        };
        out.report(level, "invalid-metadata", error, path);
    }
    let name = frontmatter
        .name
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| parent.clone());
    for error in validate_name(&name, &parent) {
        out.report(Level::Warning, "invalid-metadata", error, path);
    }
    if !missing {
        out.skills.push(Skill {
            name,
            description,
            content: body,
            file_path: path.to_path_buf(),
            disable_model_invocation: frontmatter.disable_model_invocation,
        });
    }
}

#[cfg(test)]
#[path = "tests/loader.rs"]
mod tests;
