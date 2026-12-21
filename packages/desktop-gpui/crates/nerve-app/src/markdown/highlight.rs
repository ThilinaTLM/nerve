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
use std::ops::Range;
use std::sync::{Mutex, OnceLock};

use gpui::{App, AppContext as _};
use nerve_ui::components::{SyntaxRole, SyntaxSpans};
use tree_sitter::Language;
use tree_sitter_highlight::{HighlightConfiguration, HighlightEvent, Highlighter};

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

/// Capture names we recognise, with the role each paints in. The highlighter
/// matches a query capture to the longest listed prefix.
const NAMES: &[(&str, Option<SyntaxRole>)] = &[
    ("comment", Some(SyntaxRole::Comment)),
    ("keyword", Some(SyntaxRole::Keyword)),
    ("label", Some(SyntaxRole::Keyword)),
    ("tag", Some(SyntaxRole::Type)),
    ("tag.error", Some(SyntaxRole::Removed)),
    ("string", Some(SyntaxRole::String)),
    ("string.escape", Some(SyntaxRole::Number)),
    ("string.special", Some(SyntaxRole::String)),
    ("string.special.key", Some(SyntaxRole::Property)),
    ("escape", Some(SyntaxRole::Number)),
    ("number", Some(SyntaxRole::Number)),
    ("boolean", Some(SyntaxRole::Number)),
    ("constant", Some(SyntaxRole::Number)),
    ("constant.builtin", Some(SyntaxRole::Number)),
    ("function", Some(SyntaxRole::Function)),
    ("function.builtin", Some(SyntaxRole::Function)),
    ("function.method", Some(SyntaxRole::Function)),
    ("function.macro", Some(SyntaxRole::Function)),
    ("type", Some(SyntaxRole::Type)),
    ("type.builtin", Some(SyntaxRole::Type)),
    ("constructor", Some(SyntaxRole::Type)),
    ("namespace", Some(SyntaxRole::Type)),
    ("property", Some(SyntaxRole::Property)),
    ("attribute", Some(SyntaxRole::Property)),
    ("variable", Some(SyntaxRole::Variable)),
    ("variable.builtin", Some(SyntaxRole::Keyword)),
    ("variable.parameter", Some(SyntaxRole::Variable)),
    ("operator", Some(SyntaxRole::Punctuation)),
    ("punctuation", Some(SyntaxRole::Punctuation)),
    ("punctuation.bracket", Some(SyntaxRole::Punctuation)),
    ("punctuation.delimiter", Some(SyntaxRole::Punctuation)),
    ("punctuation.special", Some(SyntaxRole::Punctuation)),
    ("text.title", Some(SyntaxRole::Keyword)),
    ("text.literal", Some(SyntaxRole::String)),
    ("text.uri", Some(SyntaxRole::Link)),
    ("text.reference", Some(SyntaxRole::Link)),
    ("text.emphasis", Some(SyntaxRole::Emphasis)),
    ("text.strong", Some(SyntaxRole::Strong)),
    ("markup.heading", Some(SyntaxRole::Keyword)),
    ("markup.raw", Some(SyntaxRole::String)),
    ("markup.link", Some(SyntaxRole::Link)),
    ("diff.plus", Some(SyntaxRole::Added)),
    ("diff.minus", Some(SyntaxRole::Removed)),
    ("diff.delta", Some(SyntaxRole::Changed)),
    ("none", None),
    ("error", None),
    ("embedded", None),
];

/// tree-sitter-md's block injections, with `include-children` on the inline
/// injection: the block grammar's `inline` nodes have children spanning their
/// text, so without it the inline grammar gets no ranges and bold, emphasis
/// and code spans never highlight.
const MARKDOWN_INJECTIONS: &str = r#"
(fenced_code_block
  (info_string
    (language) @injection.language)
  (code_fence_content) @injection.content)

((html_block) @injection.content
  (#set! injection.language "html"))

(document
  .
  (section
    .
    (thematic_break)
    (_) @injection.content
    (thematic_break))
  (#set! injection.language "yaml"))

((minus_metadata) @injection.content
  (#set! injection.language "yaml"))

((plus_metadata) @injection.content
  (#set! injection.language "toml"))

((inline) @injection.content
  (#set! injection.language "markdown_inline")
  (#set! injection.include-children))
"#;

/// The diff grammar's own query colours additions as strings; the web's theme
/// paints them with the status palette.
const DIFF_QUERY: &str = "
[(addition) (new_file)] @diff.plus
[(deletion) (old_file)] @diff.minus
(commit) @constant
(location) @diff.delta
(command) @keyword
";

/// tree-sitter-json's query lists keys before strings, for highlighters
/// where the first pattern wins; in `tree-sitter-highlight` the last does,
/// so keys came out as strings. The web paints keys as properties.
const JSON_QUERY: &str = "
(string) @string
(pair key: (_) @string.special.key)
(number) @number
[(null) (true) (false)] @constant.builtin
(escape_sequence) @escape
(comment) @comment
";

/// A grammar with its highlight query and injection query.
type Sources = (Language, String, &'static str);

/// The grammar and highlight query of a language name (the editor builds its
/// own incremental highlighter from these; injections are not used there).
pub fn grammar(lang: &str) -> Option<(Language, String)> {
    let (language, highlights, _) = sources(Lang::from_name(lang)?);
    Some((language, highlights))
}

/// The role a query capture paints in (longest listed prefix), or `None` for
/// captures that keep the default colour.
pub fn capture_role(capture: &str) -> Option<SyntaxRole> {
    let mut best: Option<(usize, Option<SyntaxRole>)> = None;
    for (name, role) in NAMES {
        let matches = capture == *name
            || capture
                .strip_prefix(name)
                .is_some_and(|rest| rest.starts_with('.'));
        if matches && best.is_none_or(|(len, _)| name.len() > len) {
            best = Some((name.len(), *role));
        }
    }
    best.and_then(|(_, role)| role)
}

fn sources(lang: Lang) -> Sources {
    use tree_sitter_javascript as js;
    use tree_sitter_typescript as ts;
    match lang {
        Lang::Bash => (
            tree_sitter_bash::LANGUAGE.into(),
            tree_sitter_bash::HIGHLIGHT_QUERY.into(),
            "",
        ),
        Lang::Css => (
            tree_sitter_css::LANGUAGE.into(),
            tree_sitter_css::HIGHLIGHTS_QUERY.into(),
            "",
        ),
        Lang::Diff => (tree_sitter_diff::LANGUAGE.into(), DIFF_QUERY.into(), ""),
        Lang::Go => (
            tree_sitter_go::LANGUAGE.into(),
            tree_sitter_go::HIGHLIGHTS_QUERY.into(),
            "",
        ),
        Lang::Html => (
            tree_sitter_html::LANGUAGE.into(),
            tree_sitter_html::HIGHLIGHTS_QUERY.into(),
            tree_sitter_html::INJECTIONS_QUERY,
        ),
        Lang::Javascript => (
            js::LANGUAGE.into(),
            format!("{}\n{}", js::HIGHLIGHT_QUERY, js::JSX_HIGHLIGHT_QUERY),
            "",
        ),
        Lang::Json => (tree_sitter_json::LANGUAGE.into(), JSON_QUERY.into(), ""),
        Lang::Markdown => (
            tree_sitter_md::LANGUAGE.into(),
            tree_sitter_md::HIGHLIGHT_QUERY_BLOCK.into(),
            MARKDOWN_INJECTIONS,
        ),
        Lang::MarkdownInline => (
            tree_sitter_md::INLINE_LANGUAGE.into(),
            tree_sitter_md::HIGHLIGHT_QUERY_INLINE.into(),
            "",
        ),
        Lang::Python => (
            tree_sitter_python::LANGUAGE.into(),
            tree_sitter_python::HIGHLIGHTS_QUERY.into(),
            "",
        ),
        Lang::Rust => (
            tree_sitter_rust::LANGUAGE.into(),
            tree_sitter_rust::HIGHLIGHTS_QUERY.into(),
            "",
        ),
        Lang::Toml => (
            tree_sitter_toml_ng::LANGUAGE.into(),
            tree_sitter_toml_ng::HIGHLIGHTS_QUERY.into(),
            "",
        ),
        Lang::Typescript => (
            ts::LANGUAGE_TYPESCRIPT.into(),
            format!("{}\n{}", js::HIGHLIGHT_QUERY, ts::HIGHLIGHTS_QUERY),
            "",
        ),
        Lang::Tsx => (
            ts::LANGUAGE_TSX.into(),
            format!(
                "{}\n{}\n{}",
                js::HIGHLIGHT_QUERY,
                js::JSX_HIGHLIGHT_QUERY,
                ts::HIGHLIGHTS_QUERY
            ),
            "",
        ),
        Lang::Xml => (
            tree_sitter_xml::LANGUAGE_XML.into(),
            tree_sitter_xml::XML_HIGHLIGHT_QUERY.into(),
            "",
        ),
        Lang::Yaml => (
            tree_sitter_yaml::LANGUAGE.into(),
            tree_sitter_yaml::HIGHLIGHTS_QUERY.into(),
            "",
        ),
    }
}

fn build(lang: Lang) -> Option<HighlightConfiguration> {
    let (language, highlights, injections) = sources(lang);
    let mut config =
        match HighlightConfiguration::new(language, lang.name(), &highlights, injections, "") {
            Ok(config) => config,
            Err(error) => {
                log::error!("highlight query for {}: {error}", lang.name());
                return None;
            }
        };
    let names: Vec<&str> = NAMES.iter().map(|(name, _)| *name).collect();
    config.configure(&names);
    Some(config)
}

fn config(lang: Lang) -> Option<&'static HighlightConfiguration> {
    static CONFIGS: [OnceLock<Option<HighlightConfiguration>>; LANGS.len()] =
        [const { OnceLock::new() }; LANGS.len()];
    CONFIGS[lang.index()].get_or_init(|| build(lang)).as_ref()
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

fn compute(lang: Lang, code: &str) -> Option<SyntaxSpans> {
    thread_local! {
        static HIGHLIGHTER: std::cell::RefCell<Highlighter> = std::cell::RefCell::new(Highlighter::new());
    }
    let config = config(lang)?;
    HIGHLIGHTER.with(|highlighter| {
        let mut highlighter = highlighter.borrow_mut();
        let events = highlighter
            .highlight(config, code.as_bytes(), None, None, |name| {
                Lang::from_name(name).and_then(config_for_injection)
            })
            .ok()?;
        let mut spans: Vec<(Range<usize>, SyntaxRole)> = Vec::new();
        let mut stack: Vec<Option<SyntaxRole>> = Vec::new();
        for event in events {
            match event.ok()? {
                HighlightEvent::HighlightStart(h) => stack.push(NAMES[h.0].1),
                HighlightEvent::HighlightEnd => {
                    stack.pop();
                }
                HighlightEvent::Source { start, end } => {
                    // The innermost capture that has a role wins.
                    let Some(role) = stack.iter().rev().find_map(|r| *r) else {
                        continue;
                    };
                    match spans.last_mut() {
                        Some((last, last_role)) if last.end == start && *last_role == role => {
                            last.end = end;
                        }
                        _ => spans.push((start..end, role)),
                    }
                }
            }
        }
        Some(spans.into())
    })
}

fn config_for_injection(lang: Lang) -> Option<&'static HighlightConfiguration> {
    config(lang)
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
