//! What a skill folder contains and the digest an approval of it names. Unlike discovery, the
//! walk applies only each directory's own ignore files.

use std::path::Path;

use sha2::{Digest, Sha256};

use super::ignore::{IGNORE_FILE_NAMES, IgnoreRules};
use crate::error::Result;

/// A folder larger than this is not a skill; it cannot be approved.
pub const MAX_FILES: usize = 2_000;

const SCRIPT_EXTENSIONS: [&str; 17] = [
    "sh", "bash", "zsh", "fish", "ps1", "bat", "cmd", "py", "js", "mjs", "cjs", "ts", "mts", "rb",
    "pl", "php", "lua",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillFile {
    /// `/`-separated, relative to the folder.
    pub path: String,
    pub bytes: u64,
    pub script: bool,
}

/// Name and whether it is walked as a directory.
fn unignored_entries(dir: &Path) -> Result<Vec<(String, bool)>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut rules = IgnoreRules::default();
    for name in IGNORE_FILE_NAMES {
        if let Ok(bytes) = std::fs::read(dir.join(name)) {
            rules.add(&nerve_compat::text::decode_utf8(&bytes), "");
        }
    }
    let mut listed = Vec::new();
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let kind = entry.file_type()?;
        let ignore_name = if kind.is_dir() {
            format!("{name}/")
        } else {
            name.clone()
        };
        if name.starts_with('.') || name == "node_modules" || rules.ignores(&ignore_name) {
            continue;
        }
        // A link to a file is a file, so its target's content is part of what is reviewed.
        let directory = kind.is_dir()
            || (kind.is_symlink()
                && !std::fs::metadata(entry.path()).is_ok_and(|data| data.is_file()));
        listed.push((name, directory));
    }
    listed.sort_by(|a, b| nerve_compat::order::locale_compare(&a.0, &b.0));
    Ok(listed)
}

fn is_script(name: &str, data: &std::fs::Metadata) -> bool {
    let extension = Path::new(name)
        .extension()
        .map(|ext| ext.to_string_lossy().to_lowercase());
    if extension.is_some_and(|ext| SCRIPT_EXTENSIONS.contains(&ext.as_str())) {
        return true;
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::PermissionsExt::mode(&data.permissions()) & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        let _ = data;
        false
    }
}

fn walk(directory: &Path, prefix: &str, found: &mut Vec<SkillFile>) -> Result<()> {
    for (name, is_directory) in unignored_entries(directory)? {
        if found.len() > MAX_FILES {
            return Ok(());
        }
        let path = directory.join(&name);
        let relative = format!("{prefix}{name}");
        if is_directory {
            walk(&path, &format!("{relative}/"), found)?;
            continue;
        }
        if let Ok(data) = std::fs::metadata(&path)
            && data.is_file()
        {
            found.push(SkillFile {
                path: relative,
                bytes: data.len(),
                script: is_script(&name, &data),
            });
        }
    }
    Ok(())
}

/// The files of a skill folder, in code unit order. Blocking file work.
pub fn skill_files(folder: &Path) -> Result<Vec<SkillFile>> {
    let mut found = Vec::new();
    walk(folder, "", &mut found)?;
    found.sort_by(|a, b| nerve_compat::order::compare_code_units(&a.path, &b.path));
    Ok(found)
}

/// `sha256:<hex>` over path, length and content of every file. Blocking file work.
pub fn skill_digest(folder: &Path, files: &[SkillFile]) -> Result<String> {
    let mut hash = Sha256::new();
    if files.len() > MAX_FILES {
        hash.update(b"too-many-files\0");
    }
    for file in files {
        let content = std::fs::read(folder.join(&file.path))?;
        hash.update(format!("{}\0{}\0", file.path, content.len()));
        hash.update(&content);
        hash.update(b"\0");
    }
    let hex: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("sha256:{hex}"))
}
