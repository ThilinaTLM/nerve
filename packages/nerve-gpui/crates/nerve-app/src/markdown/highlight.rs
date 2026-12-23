//! Syntax highlighting with tree-sitter for a fixed set of languages, inside
//! the web's budget. Results are cached by `(language, hash)`; the UI asks
//! with [`highlighted`], which never blocks: a miss computes on a background
//! task and refreshes the windows when done. [`highlight`] is the synchronous,
//! cached form for background code and tests.
//!
//! Token roles mirror `ui-kit/src/lib/highlighting/syntax-theme.ts`; the
//! colours come from the theme's `syntax` section.

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Mutex, OnceLock};

use gpui::{App, AppContext as _};
use nerve_ui::components::SyntaxSpans;

#[cfg_attr(target_family = "wasm", path = "../unavailable/grammars.rs")]
mod grammars;

use grammars::compute;
#[cfg(not(target_family = "wasm"))]
pub use grammars::{capture_role, grammar};

/// Same limits as `highlight-policy.ts`.
pub const MAX_CODE_UNITS: usize = 8_000;
pub const MAX_LINES: usize = 160;
/// Highlighted results kept.
const CACHE_ENTRIES: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Lang {
    Bash,
    Css,
    Diff,
    Go,
    Html,
    Javascript,
    Json,
    Markdown,
    MarkdownInline,
    Python,
    Rust,
    Toml,
    Typescript,
    Tsx,
    Xml,
    Yaml,
}

const LANGS: [Lang; 16] = [
    Lang::Bash,
    Lang::Css,
    Lang::Diff,
    Lang::Go,
    Lang::Html,
    Lang::Javascript,
    Lang::Json,
    Lang::Markdown,
    Lang::MarkdownInline,
    Lang::Python,
    Lang::Rust,
    Lang::Toml,
    Lang::Typescript,
    Lang::Tsx,
    Lang::Xml,
    Lang::Yaml,
];

impl Lang {
    /// A fence info word or an injected language name.
    fn from_name(name: &str) -> Option<Lang> {
        Some(match name.trim().to_ascii_lowercase().as_str() {
            "bash" | "sh" | "shell" | "zsh" | "shellscript" | "console" | "shell-session" => {
                Lang::Bash
            }
            "css" => Lang::Css,
            "diff" | "patch" | "udiff" => Lang::Diff,
            "go" | "golang" => Lang::Go,
            "html" | "htm" | "xhtml" => Lang::Html,
            "javascript" | "js" | "jsx" | "mjs" | "cjs" | "node" => Lang::Javascript,
            "json" | "jsonc" | "json5" => Lang::Json,
            "markdown" | "md" => Lang::Markdown,
            "markdown_inline" => Lang::MarkdownInline,
            "python" | "py" | "python3" => Lang::Python,
            "rust" | "rs" => Lang::Rust,
            "toml" => Lang::Toml,
            "typescript" | "ts" | "mts" | "cts" => Lang::Typescript,
            "tsx" => Lang::Tsx,
            "xml" | "svg" | "xsl" | "xslt" | "plist" => Lang::Xml,
            "yaml" | "yml" => Lang::Yaml,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Lang::Bash => "bash",
            Lang::Css => "css",
            Lang::Diff => "diff",
            Lang::Go => "go",
            Lang::Html => "html",
            Lang::Javascript => "javascript",
            Lang::Json => "json",
            Lang::Markdown => "markdown",
            Lang::MarkdownInline => "markdown_inline",
            Lang::Python => "python",
            Lang::Rust => "rust",
            Lang::Toml => "toml",
            Lang::Typescript => "typescript",
            Lang::Tsx => "tsx",
            Lang::Xml => "xml",
            Lang::Yaml => "yaml",
        }
    }

    fn index(self) -> usize {
        LANGS.iter().position(|l| *l == self).unwrap_or(0)
    }
}

/// Maps a file path to the language name `highlight` takes (`"rust"` for
/// `src/main.rs`), or `None` when the language is not supported.
pub fn language_for_path(path: &str) -> Option<&'static str> {
    let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let lang = match file {
        ".bashrc" | ".bash_profile" | ".zshrc" | ".profile" => Lang::Bash,
        _ => {
            let (_, extension) = file.rsplit_once('.')?;
            match extension.to_ascii_lowercase().as_str() {
                "sh" | "bash" | "zsh" => Lang::Bash,
                "css" => Lang::Css,
                "diff" | "patch" => Lang::Diff,
                "go" => Lang::Go,
                "html" | "htm" => Lang::Html,
                "js" | "jsx" | "mjs" | "cjs" => Lang::Javascript,
                "json" | "jsonc" | "json5" => Lang::Json,
                "md" | "markdown" => Lang::Markdown,
                "py" | "pyi" => Lang::Python,
                "rs" => Lang::Rust,
                "toml" => Lang::Toml,
                "ts" | "mts" | "cts" => Lang::Typescript,
                "tsx" => Lang::Tsx,
                "xml" | "svg" | "xsl" | "xslt" | "plist" => Lang::Xml,
                "yaml" | "yml" => Lang::Yaml,
                _ => return None,
            }
        }
    };
    Some(lang.name())
}

/// Whether `code` is within the web's budget (`isWithinHighlightBudget`).
pub fn within_budget(code: &str) -> bool {
    // UTF-16 units never exceed the byte length, so only count them when the
    // byte length is over the limit.
    let units = if code.len() <= MAX_CODE_UNITS {
        0
    } else {
        code.encode_utf16().count()
    };
    units <= MAX_CODE_UNITS && code.bytes().filter(|b| *b == b'\n').count() < MAX_LINES
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    lang: Lang,
    hash: u64,
}

impl Key {
    fn new(lang: Lang, code: &str) -> Self {
        let mut hasher = DefaultHasher::new();
        code.hash(&mut hasher);
        Key {
            lang,
            hash: hasher.finish(),
        }
    }
}

#[derive(Default)]
struct Cache {
    /// `None` when the grammar failed, so it is not retried every frame.
    done: HashMap<Key, Option<SyntaxSpans>>,
    order: VecDeque<Key>,
    pending: HashSet<Key>,
}

impl Cache {
    fn finish(&mut self, key: Key, spans: Option<SyntaxSpans>) {
        self.pending.remove(&key);
        if self.done.insert(key, spans).is_none() {
            self.order.push_back(key);
            while self.order.len() > CACHE_ENTRIES {
                if let Some(oldest) = self.order.pop_front() {
                    self.done.remove(&oldest);
                }
            }
        }
    }
}

fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(Mutex::default)
}

/// Highlights `code` as `lang` (a fence word or a name from
/// [`language_for_path`]), synchronously. `None` for an unknown language or
/// code over the budget. Cached.
#[cfg_attr(not(test), expect(dead_code, reason = "used by tool views (WP4)"))]
pub fn highlight(code: &str, lang: &str) -> Option<SyntaxSpans> {
    let lang = Lang::from_name(lang)?;
    if !within_budget(code) {
        return None;
    }
    let key = Key::new(lang, code);
    if let Some(hit) = cache().lock().ok()?.done.get(&key) {
        return hit.clone();
    }
    let spans = compute(lang, code);
    cache().lock().ok()?.finish(key, spans.clone());
    spans
}

/// The cached highlight of `code`, or `None` while it is computed on a
/// background task (the windows refresh when it finishes), for an unknown
/// language, or over the budget.
pub fn highlighted(code: &str, lang: &str, cx: &App) -> Option<SyntaxSpans> {
    let lang = Lang::from_name(lang)?;
    if !within_budget(code) {
        return None;
    }
    let key = Key::new(lang, code);
    {
        let mut cache = cache().lock().ok()?;
        if let Some(hit) = cache.done.get(&key) {
            return hit.clone();
        }
        if !cache.pending.insert(key) {
            return None;
        }
    }
    let code = code.to_owned();
    let task = cx.background_spawn(async move { compute(lang, &code) });
    cx.spawn(async move |cx| {
        let spans = task.await;
        if let Ok(mut cache) = cache().lock() {
            cache.finish(key, spans);
        }
        cx.update(|cx| cx.refresh_windows());
    })
    .detach();
    None
}

#[cfg(test)]
#[path = "tests/highlight.rs"]
mod tests;
