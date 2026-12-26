//! What is typed in "Go to file" (the web's `quick-open-query.ts`).

/// The path to look for, and the line to show in the file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileQuery {
    pub path: String,
    pub line: Option<u32>,
}

impl FileQuery {
    /// Takes a trailing `:line` or `:line:column` off the text.
    pub fn parse(text: &str) -> Self {
        let text = text.trim();
        let number = |s: &str| {
            (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse::<u32>().ok())
        };
        if let Some((rest, last)) = text.rsplit_once(':')
            && let Some(last) = number(last)
        {
            let (path, line) = match rest.rsplit_once(':') {
                Some((path, line)) if number(line).is_some() => (path, number(line).flatten()),
                _ => (rest, last),
            };
            if let Some(line) = line.filter(|line| *line > 0) {
                return Self {
                    path: path.trim().to_string(),
                    line: Some(line),
                };
            }
        }
        Self {
            path: text.strip_suffix(':').unwrap_or(text).trim().to_string(),
            line: None,
        }
    }
}

/// Open files as recent ones: the last opened first, the active one before
/// them, each once.
pub fn recent_files<'a>(open: impl Iterator<Item = &'a str>, active: Option<&str>) -> Vec<String> {
    let mut paths: Vec<&str> = open.collect();
    paths.reverse();
    let mut recent: Vec<String> = Vec::with_capacity(paths.len());
    let first = active.filter(|active| paths.contains(active));
    for path in first.into_iter().chain(paths.iter().copied()) {
        if !recent.iter().any(|known| known == path) {
            recent.push(path.to_string());
        }
    }
    recent
}

#[cfg(test)]
#[path = "tests/file_query.rs"]
mod tests;
