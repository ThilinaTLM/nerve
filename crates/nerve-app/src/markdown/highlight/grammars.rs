//! The tree-sitter grammars and highlight queries, and running them.

use std::ops::Range;
use std::sync::OnceLock;

use nerve_ui::components::{SyntaxRole, SyntaxSpans};
use tree_sitter::Language;
use tree_sitter_highlight::{HighlightConfiguration, HighlightEvent, Highlighter};

use super::{LANGS, Lang};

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
                tracing::error!("highlight query for {}: {error}", lang.name());
                return None;
            }
        };
    let names: Vec<&str> = NAMES.iter().map(|(name, _)| *name).collect();
    config.configure(&names);
    Some(config)
}

#[cfg(not(target_family = "wasm"))]
fn config(lang: Lang) -> Option<&'static HighlightConfiguration> {
    static CONFIGS: [OnceLock<Option<HighlightConfiguration>>; LANGS.len()] =
        [const { OnceLock::new() }; LANGS.len()];
    CONFIGS[lang.index()].get_or_init(|| build(lang)).as_ref()
}

/// Grammars cannot be shared between threads in a browser build, which has one.
#[cfg(target_family = "wasm")]
fn config(lang: Lang) -> Option<&'static HighlightConfiguration> {
    thread_local! {
        static CONFIGS: [OnceLock<Option<&'static HighlightConfiguration>>; LANGS.len()] =
            const { [const { OnceLock::new() }; LANGS.len()] };
    }
    CONFIGS.with(|configs| {
        *configs[lang.index()].get_or_init(|| build(lang).map(|c| &*Box::leak(Box::new(c))))
    })
}

pub(super) fn compute(lang: Lang, code: &str) -> Option<SyntaxSpans> {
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
