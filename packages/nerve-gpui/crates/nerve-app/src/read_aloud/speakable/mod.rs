//! Markdown → plain speakable prose (the web's `speakable-text.ts`). Speech
//! engines read every character they get, so structure is turned into
//! sentences: headings and list items stand alone, code blocks, commands and
//! tables are explained the way a person would point at them on screen, inline
//! code identifiers are split into words, and symbols and units become words.
//! The result has one sentence group per line, each ending in punctuation so
//! the daemon's sentence splitter can stream it sentence by sentence.
//!
//! Unlike the web, which looks a sentence up in the rendered text, every
//! segment knows the bytes of the Markdown source it reads.

mod code;
mod prose;

use std::ops::Range;
use std::sync::LazyLock;

use fancy_regex::Regex;

use crate::markdown::parse::{Block, BlockKind, Code, Inline, Item, Style, Table};
use crate::mermaid;
use code::{CodeReading, classify_code};
use prose::{Captures, clean_prose, link_words, replace, rule, say_acronyms, url_host};

/// Tables up to this size are read row by row; larger ones are described.
const SMALL_TABLE_MAX_ROWS: usize = 6;
const SMALL_TABLE_MAX_COLUMNS: usize = 4;
const SMALL_TABLE_MAX_CELL_CHARS: usize = 40;
const TABLE_DESCRIBE_MAX_HEADERS: usize = 4;
/// Up to this many non-empty lines, a code example is "short".
const SHORT_EXAMPLE_MAX_LINES: usize = 10;

/// A stretch of the speakable text and where it comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    /// Bytes of the speakable text.
    pub range: Range<usize>,
    /// The top-level block of the document it reads.
    pub block: usize,
    /// Bytes of the Markdown source: the sentence, or the whole block for
    /// code and tables, which are read as a summary.
    pub source: Range<usize>,
}

/// A text as it is spoken.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    pub text: String,
    /// Empty for plain text, which has nothing to highlight or skip.
    pub segments: Vec<Segment>,
    /// The top-level blocks that are headings, in order.
    pub headings: Vec<usize>,
}

impl Reading {
    /// Text that is already speakable.
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    /// The reading of a document's top-level blocks.
    pub fn of<'a>(blocks: impl IntoIterator<Item = &'a Block>) -> Self {
        let mut out = Self::default();
        for (ix, block) in blocks.into_iter().enumerate() {
            if let BlockKind::Heading(_, inline) = &block.kind
                && !inline.text.trim().is_empty()
            {
                out.headings.push(ix);
            }
            for line in block_lines(block) {
                let text = finish_sentence(&line.text);
                if text.is_empty() {
                    continue;
                }
                if !out.text.is_empty() {
                    out.text.push('\n');
                }
                line_segments(&line, &text, out.text.len(), ix, &mut out.segments);
                out.text.push_str(&text);
            }
        }
        out
    }
}

/// A line of speech with what it was made from.
struct Line {
    text: String,
    from: Origin,
}

enum Origin {
    /// The sentences of the visible text, as source ranges with their length.
    Prose(Vec<Sentence>),
    /// A summary of the block at these source bytes.
    Block(Range<usize>),
}

struct Sentence {
    source: Range<usize>,
    chars: usize,
}

static SENTENCE_BREAK: LazyLock<Regex> = LazyLock::new(|| rule(r"(?<=[.!?])\s+"));

/// The byte ranges of the sentences of `text`, without the space around them.
fn sentences(text: &str) -> Vec<Range<usize>> {
    let start = text.len() - text.trim_start().len();
    let end = text.trim_end().len().max(start);
    let mut out = Vec::new();
    let mut at = start;
    for found in SENTENCE_BREAK.find_iter(&text[start..end]).flatten() {
        out.push(at..start + found.start());
        at = start + found.end();
    }
    out.push(at..end);
    out.retain(|r| !r.is_empty());
    out
}

fn line_segments(line: &Line, text: &str, offset: usize, block: usize, out: &mut Vec<Segment>) {
    let sources = match &line.from {
        Origin::Block(source) => {
            return out.push(Segment {
                range: offset..offset + text.len(),
                block,
                source: source.clone(),
            });
        }
        Origin::Prose(sources) => sources,
    };
    let spoken = sentences(text);
    let total: usize = sources.iter().map(|s| s.chars).sum();
    for (ix, range) in spoken.iter().enumerate() {
        // By position when both have as many sentences, else by where the
        // spoken one sits in the line (symbols and links change how many
        // sentences speech has).
        let source = if spoken.len() == sources.len() {
            Some(ix)
        } else {
            let middle = (range.start + range.end) as f64 / 2. / text.len() as f64;
            let mut seen = 0;
            sources
                .iter()
                .position(|s| {
                    seen += s.chars;
                    middle <= seen as f64 / total as f64
                })
                .or(sources.len().checked_sub(1))
        };
        let Some(source) = source else { continue };
        out.push(Segment {
            range: offset + range.start..offset + range.end,
            block,
            source: sources[source].source.clone(),
        });
    }
}

// --- Blocks -------------------------------------------------------------------

fn block_lines(block: &Block) -> Vec<Line> {
    match &block.kind {
        // A footnote's text is not read; its mark in the text is dropped.
        BlockKind::Paragraph(inline) if inline.text.starts_with("[^") => Vec::new(),
        BlockKind::Paragraph(inline) | BlockKind::Heading(_, inline) => vec![prose_line(inline)],
        BlockKind::List { items, .. } => items.iter().flat_map(item_lines).collect(),
        BlockKind::Quote(children) => prefixed(lines(children), "Quote: "),
        BlockKind::Code(code) => vec![Line {
            text: code_block(code),
            from: Origin::Block(block.range.clone()),
        }],
        BlockKind::Table(table) => vec![Line {
            text: table_text(table),
            from: Origin::Block(block.range.clone()),
        }],
        // A horizontal rule is a pause: the sentence break around it is
        // enough.
        BlockKind::Rule | BlockKind::Html(_) => Vec::new(),
    }
}

/// The lines of nested blocks that say something.
fn lines(blocks: &[Block]) -> Vec<Line> {
    let mut lines: Vec<Line> = blocks.iter().flat_map(block_lines).collect();
    lines.retain(|line| !line.text.trim().is_empty());
    lines
}

fn prefixed(mut lines: Vec<Line>, prefix: &str) -> Vec<Line> {
    if let Some(first) = lines.first_mut() {
        first.text.insert_str(0, prefix);
    }
    lines
}

fn item_lines(item: &Item) -> Vec<Line> {
    let lines = lines(&item.blocks);
    match item.checked {
        Some(true) => prefixed(lines, "Done: "),
        Some(false) => prefixed(lines, "To do: "),
        None => lines,
    }
}

fn prose_line(inline: &Inline) -> Line {
    let sources = sentences(&inline.text)
        .into_iter()
        .map(|range| Sentence {
            chars: range.len(),
            source: inline.map.to_source(range.start)..inline.map.to_source(range.end),
        })
        .collect();
    Line {
        text: inline_text(inline),
        from: Origin::Prose(sources),
    }
}

/// A code block is pointed at, not read: one sentence saying what it shows.
fn code_block(code: &Code) -> String {
    let lang = code.lang.as_deref().unwrap_or_default().to_lowercase();
    let lines = code.text.lines().filter(|l| !l.trim().is_empty()).count();
    let article = |name: &str| {
        if name.starts_with(['A', 'E', 'I', 'O', 'U', 'a', 'e', 'i', 'o', 'u']) {
            "an"
        } else {
            "a"
        }
    };
    let name = match lang.as_str() {
        "mermaid" | "plantuml" | "puml" | "graphviz" | "dot" | "d2" => {
            return "There's a diagram on screen.".into();
        }
        lang if mermaid::is_mermaid(lang) => return "There's a diagram on screen.".into(),
        "bash" | "sh" | "zsh" | "fish" | "shell" | "console" | "shellsession" | "terminal"
        | "powershell" | "ps1" | "pwsh" | "cmd" | "bat" => {
            return if lines > 1 {
                "There are commands to run on screen.".into()
            } else {
                "There's a command to run on screen.".into()
            };
        }
        "diff" | "patch" => return "There's a code change on screen.".into(),
        "json" | "jsonc" | "json5" | "yaml" | "yml" | "toml" | "ini" | "env" | "dotenv" | "xml" => {
            let data = match lang.as_str() {
                "yaml" | "yml" => "YAML",
                "toml" => "TOML",
                "ini" => "INI",
                "env" | "dotenv" => "env",
                "xml" => "XML",
                _ => "JSON",
            };
            return format!("There's {} {data} snippet on screen.", article(data));
        }
        "ts" | "tsx" | "typescript" => "TypeScript",
        "js" | "jsx" | "mjs" | "cjs" | "javascript" => "JavaScript",
        "py" | "python" => "Python",
        "rs" | "rust" => "Rust",
        "go" | "golang" => "Go",
        "java" => "Java",
        "kt" | "kotlin" => "Kotlin",
        "swift" => "Swift",
        "rb" | "ruby" => "Ruby",
        "php" => "PHP",
        "c" | "h" => "C",
        "cpp" | "c++" | "cc" | "hpp" => "C plus plus",
        "cs" | "csharp" => "C sharp",
        "sql" => "SQL",
        "html" => "HTML",
        "css" => "CSS",
        "scss" => "SCSS",
        "svelte" => "Svelte",
        "vue" => "Vue",
        "md" | "markdown" => "Markdown",
        "dockerfile" => "Dockerfile",
        "makefile" => "Makefile",
        "lua" => "Lua",
        "dart" => "Dart",
        "scala" => "Scala",
        "zig" => "Zig",
        "graphql" => "GraphQL",
        "proto" => "Protobuf",
        _ => return "There's a code example on screen.".into(),
    };
    if lines <= SHORT_EXAMPLE_MAX_LINES {
        format!("There's a short {name} example on screen.")
    } else {
        format!("There's {} {name} example on screen.", article(name))
    }
}

// --- Tables -------------------------------------------------------------------

/// Tables are explained the way a person would: first what the table relates
/// ("The table lists power for each type."), then each row as a short
/// sentence. Tables too large or too rich to walk through are described.
fn table_text(table: &Table) -> String {
    let texts = |row: &[Inline]| -> Vec<String> { row.iter().map(inline_text).collect() };
    let mut headers = texts(&table.header);
    let body: Vec<Vec<String>> = table.rows.iter().map(|row| texts(row)).collect();
    let columns = body
        .iter()
        .map(Vec::len)
        .chain([headers.len()])
        .max()
        .unwrap_or(0);
    headers.resize(columns, String::new());
    let plain = table
        .rows
        .iter()
        .chain([&table.header])
        .flatten()
        .all(|cell| cell.images.is_empty());
    let small = (1..=SMALL_TABLE_MAX_ROWS).contains(&body.len())
        && (2..=SMALL_TABLE_MAX_COLUMNS).contains(&columns)
        && headers.iter().any(|h| !h.is_empty())
        && plain
        && body
            .iter()
            .chain([&headers])
            .flatten()
            .all(|cell| cell.chars().count() <= SMALL_TABLE_MAX_CELL_CHARS);
    if !small {
        return describe_table(&headers, body.len());
    }

    let labels: Vec<String> = headers
        .iter()
        .enumerate()
        .map(|(ix, text)| match header_name(text) {
            name if name.is_empty() => format!("column {}", ix + 1),
            name => name,
        })
        .collect();
    let cell = |row: &[String], ix: usize| row.get(ix).cloned().unwrap_or_default();
    // A first column of row numbers labels rows; the rest are its values.
    let numbered = matches!(headers[0].as_str(), "" | "#")
        && body.iter().all(|row| {
            let first = cell(row, 0);
            first
                .strip_prefix('#')
                .unwrap_or(&first)
                .bytes()
                .all(|b| b.is_ascii_digit())
        });
    let subject = if numbered { "row" } else { &labels[0] };
    let mut out = vec![format!(
        "The table lists {} for each {subject}.",
        list_phrase(&labels[1..])
    )];
    for (row_ix, row) in body.iter().enumerate() {
        let label = if numbered {
            format!("Row {}", row_ix + 1)
        } else {
            cell(row, 0)
        };
        let values: Vec<String> = (1..columns)
            .filter_map(|ix| {
                let value = cell(row, ix);
                if value.is_empty() {
                    return None;
                }
                let value = lower_plain_words(&value);
                // Two columns read as "Steam: coal."; wider ones name each
                // value.
                Some(if columns == 2 && !numbered {
                    value
                } else {
                    format!("{} {value}", labels[ix])
                })
            })
            .collect();
        match (label.is_empty(), values.is_empty()) {
            (true, true) => {}
            (false, true) => out.push(format!("{label}.")),
            (true, false) => out.push(format!("{}.", values.join(", "))),
            (false, false) => out.push(format!("{label}: {}.", values.join(", "))),
        }
    }
    out.join(" ")
}

static BRACKETS: LazyLock<Regex> = LazyLock::new(|| rule(r"\([^)]*\)|\[[^\]]*\]"));

/// A column header as spoken mid-sentence: brackets ("Result [V]", "Script
/// (first attempt)"), number signs and trailing punctuation ("Worked?") are
/// dropped, so the header reads as a plain name.
fn header_name(header: &str) -> String {
    let name = replace(header, &BRACKETS, " ").replace('#', " ");
    let name = collapse_spaces(&name);
    lower_plain_words(name.trim_end_matches(|c: char| c.is_whitespace() || ".,;:!?".contains(c)))
}

static PLAIN_WORDS: LazyLock<Regex> =
    LazyLock::new(|| rule(r"^[A-Z][a-z]+(?: (?:[a-z][a-z'-]*|I))*$"));

/// Lowercases text read mid-sentence when it is safe: a capitalized word
/// followed only by lowercase words ("Size", "Overhead wire"). Anything else
/// keeps its case: acronyms and mixed case (URL, macOS), several capitals (New
/// York), digits (Apache 2.0). A single capitalized proper noun (Kokoro) is
/// lowercased too; that is harmless when spoken.
fn lower_plain_words(text: &str) -> String {
    if PLAIN_WORDS.is_match(text).unwrap_or(false) {
        text[..1].to_lowercase() + &text[1..]
    } else {
        text.to_string()
    }
}

fn describe_table(headers: &[String], rows: usize) -> String {
    let rows = format!("{rows} {}", if rows == 1 { "row" } else { "rows" });
    let names: Vec<String> = headers
        .iter()
        .map(|h| header_name(h))
        .filter(|n| !n.is_empty())
        .collect();
    if names.is_empty() {
        return format!("There's a table on screen with {rows}.");
    }
    let listed = if names.len() > TABLE_DESCRIBE_MAX_HEADERS {
        format!(
            "{} and more",
            names[..TABLE_DESCRIBE_MAX_HEADERS].join(", ")
        )
    } else {
        list_phrase(&names)
    };
    format!("There's a table on screen with {rows}, comparing {listed}.")
}

fn list_phrase(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [only] => only.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

// --- Inline -------------------------------------------------------------------

// Code spans pointed at rather than read; resolved per sentence.
const COMMAND_MARK: &str = "\u{1}command\u{1}";
const CODE_MARK: &str = "\u{1}code\u{1}";
const COMMAND_RUN_MARK: &str = "\u{1}commands\u{1}";

/// The words of an inline text.
fn inline_text(inline: &Inline) -> String {
    let said = say_range(inline, 0..inline.text.len(), true);
    let out: Vec<String> = sentences(&said)
        .into_iter()
        .map(|range| resolve_code_marks(&said[range]))
        .collect();
    collapse_spaces(&out.join(" "))
}

/// The words of `range`: plain text cleaned, code classified, images as their
/// alt text and, with `links`, links by their label or host.
fn say_range(inline: &Inline, range: Range<usize>, links: bool) -> String {
    let mut out = String::new();
    let mut at = 0;
    let mut skip_to = range.start;
    for segment in &inline.segments {
        let piece = at..at + segment.len;
        at = piece.end;
        if piece.end <= skip_to || piece.start >= range.end {
            continue;
        }
        if links && let Some(link) = inline.links.iter().find(|l| l.range.contains(&piece.start)) {
            out.push_str(&link_text(inline, link.range.clone(), &link.href));
            skip_to = link.range.end;
            continue;
        }
        let text = &inline.text[piece.clone()];
        if segment.style.has(Style::CODE) {
            match classify_code(text) {
                CodeReading::Words(words) => out.push_str(&words),
                CodeReading::Command => out.push_str(COMMAND_MARK),
                CodeReading::Code => out.push_str(CODE_MARK),
            }
        } else if segment.style.has(Style::IMAGE) {
            let named = inline
                .images
                .iter()
                .any(|i| i.has_alt && i.range.contains(&piece.start));
            if named {
                out.push_str(&clean_prose(text));
            }
        } else {
            out.push_str(&clean_prose(&replace(text, &FOOTNOTE_MARK, "")));
        }
    }
    out
}

static FOOTNOTE_MARK: LazyLock<Regex> = LazyLock::new(|| rule(r"\[\^[^\]\s]+\]"));
static SCHEME: LazyLock<Regex> = LazyLock::new(|| rule(r"(?i)^[a-z][a-z0-9+.-]*://"));

fn link_text(inline: &Inline, range: Range<usize>, href: &str) -> String {
    let label = inline.text[range.clone()].trim();
    // `<me@x.dev>` has the bare address as its label and href.
    if href.starts_with("mailto:") || href == label && label.contains('@') {
        return label.to_string();
    }
    let bare = |url: &str| {
        replace(url, &SCHEME, "")
            .trim_end_matches('/')
            .to_lowercase()
    };
    let is_url = SCHEME.is_match(label).unwrap_or(false);
    if label.is_empty() || is_url || bare(label) == bare(href) {
        return link_words(url_host(href));
    }
    say_range(inline, range, false)
}

macro_rules! any_mark {
    () => {
        "(?:\u{1}command\u{1}|\u{1}code\u{1})"
    };
}
macro_rules! pointer {
    () => {
        "(?:\u{1}command\u{1}|\u{1}code\u{1}|\u{1}commands\u{1})"
    };
}
/// Several code spans in a row are pointed at once: "`a`, `b` and `c`",
/// "`a` · `b`", "`a`/`b`".
static MARK_RUN: LazyLock<Regex> = LazyLock::new(|| {
    rule(concat!(
        any_mark!(),
        r"(?:(?:\s*[,;/…]\s*(?:(?:…|and|or)\s*)?|\s+(?:and|or)\s+)",
        any_mark!(),
        ")+"
    ))
});
/// A bracket holding only code says nothing when spoken:
/// "100 (`[+100 more]`)".
static POINTER_ONLY_BRACKET: LazyLock<Regex> =
    LazyLock::new(|| rule(concat!(r"\s*\(\s*", pointer!(), r"\s*\)")));
/// An article the pointer already has: "a `x[0]` footer" → "the code shown
/// footer".
static ARTICLE_BEFORE_POINTER: LazyLock<Regex> =
    LazyLock::new(|| rule(concat!(r"(?i)\b(?:an?|the)\s+(?=", pointer!(), ")")));

/// In one sentence, the first command is "the command shown" and later ones
/// "another command shown"; other code is "the code shown". A run of code
/// spans (joined by commas, "and", "or", slashes) is one pointer: "the
/// commands shown" when all are commands, else "the code shown".
fn resolve_code_marks(sentence: &str) -> String {
    if !sentence.contains('\u{1}') {
        return sentence.to_string();
    }
    let next = replace(sentence, &MARK_RUN, |run: &Captures| {
        if run[0].contains(CODE_MARK) {
            CODE_MARK
        } else {
            COMMAND_RUN_MARK
        }
        .to_string()
    });
    let next = replace(&next, &POINTER_ONLY_BRACKET, "");
    let next = replace(&next, &ARTICLE_BEFORE_POINTER, "");
    next.replacen(COMMAND_MARK, "the command shown", 1)
        .replace(COMMAND_MARK, "another command shown")
        .replace(COMMAND_RUN_MARK, "the commands shown")
        .replace(CODE_MARK, "the code shown")
}

// --- Sentences ----------------------------------------------------------------

static SPACE_BEFORE_STOP: LazyLock<Regex> = LazyLock::new(|| rule(r"\s+([.,;:!?])"));

fn collapse_spaces(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    replace(&text, &SPACE_BEFORE_STOP, "${1}")
}

/// A short tag ("[V]", "[J]") is noise once defined: "[V] = verified".
static TAG: LazyLock<Regex> = LazyLock::new(|| rule(r"\s*\[[A-Z]{1,3}\](?!\s+means\b)"));
/// "the `src/` folder" reads "src folder folder" otherwise.
static FOLDER_TWICE: LazyLock<Regex> =
    LazyLock::new(|| rule(r"\bfolder (?=(?:folder|directory)\b)"));
static POINTER_STARTS_SENTENCE: LazyLock<Regex> =
    LazyLock::new(|| rule(r"(^|[.!?]\s+)(the|another) (?=(?:code|commands?) shown)"));

/// Ends a sentence with punctuation the daemon's splitter recognizes; empty
/// when it has nothing to say.
fn finish_sentence(text: &str) -> String {
    let sentence = collapse_spaces(&say_acronyms(text));
    let sentence = replace(&sentence, &TAG, "");
    let sentence = replace(&sentence, &FOLDER_TWICE, "");
    let sentence = replace(&sentence, &POINTER_STARTS_SENTENCE, |c: &Captures| {
        let word = if &c[2] == "the" { "The" } else { "Another" };
        format!("{}{word} ", &c[1])
    });
    let sentence = sentence.trim();
    if !sentence.contains(char::is_alphanumeric) {
        return String::new();
    }
    // A sentence may end inside quotes or brackets: `He said "done."`.
    let inner = sentence.trim_end_matches([')', ']', '"', '\'', '”', '’', '»', '*']);
    if inner.ends_with(['.', '!', '?', '…']) {
        return sentence.to_string();
    }
    let open = sentence.trim_end_matches([',', ';', ':', '-', '–', '—']);
    format!("{}.", open.trim_end())
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
