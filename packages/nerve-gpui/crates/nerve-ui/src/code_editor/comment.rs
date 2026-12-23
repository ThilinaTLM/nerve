//! Toggle line comment (Mod+/): the comment syntax per language and the text
//! transform. Languages without a line comment use their block comment on
//! each line (`/* x */`, `<!-- x -->`), as CodeMirror does.

/// How a language writes a comment on one line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommentSyntax {
    pub open: &'static str,
    pub close: Option<&'static str>,
}

/// The comment syntax for a language name of the syntax factory, if it has
/// one (JSON and diffs do not).
pub fn comment_syntax(language: &str) -> Option<CommentSyntax> {
    let line = |open| CommentSyntax { open, close: None };
    Some(match language {
        "rust" | "typescript" | "tsx" | "javascript" | "go" | "java" | "c" | "cpp" | "csharp"
        | "kotlin" | "swift" | "php" | "scss" => line("//"),
        "python" | "bash" | "toml" | "yaml" | "ruby" | "dockerfile" => line("#"),
        "css" => CommentSyntax {
            open: "/*",
            close: Some("*/"),
        },
        "html" | "xml" | "markdown" | "svelte" | "vue" => CommentSyntax {
            open: "<!--",
            close: Some("-->"),
        },
        _ => return None,
    })
}

/// Comments every non-blank line of `block`, or uncomments them when all of
/// them are commented. `block` is whole lines (each but the last ends in
/// `\n`). Comment markers go at the block's smallest indent.
pub fn toggle(block: &str, syntax: CommentSyntax) -> String {
    let lines: Vec<&str> = block.split_inclusive('\n').collect();
    let body = |l: &str| l.trim_end_matches(['\n', '\r']).to_string();
    let open = syntax.open;
    let close = syntax.close;
    let is_commented = |l: &str| {
        let t = body(l);
        let t = t.trim();
        t.starts_with(open)
            && close.is_none_or(|c| t.ends_with(c) && t.len() >= open.len() + c.len())
    };
    let content: Vec<&&str> = lines
        .iter()
        .filter(|l| !body(l).trim().is_empty())
        .collect();
    if content.is_empty() {
        return block.to_string();
    }
    let uncomment = content.iter().all(|l| is_commented(l));
    let indent = content
        .iter()
        .map(|l| body(l).len() - body(l).trim_start().len())
        .min()
        .unwrap_or(0);
    let mut out = String::with_capacity(block.len() + lines.len() * 4);
    for line in &lines {
        let text = body(line);
        let eol = &line[text.len()..];
        if text.trim().is_empty() {
            out.push_str(line);
        } else if uncomment {
            let at = text.len() - text.trim_start().len();
            let mut rest = text[at..].strip_prefix(open).unwrap_or(&text[at..]);
            rest = rest.strip_prefix(' ').unwrap_or(rest);
            let mut rest = rest.trim_end().to_string();
            if let Some(r) = close.and_then(|c| rest.strip_suffix(c)) {
                rest = r.trim_end().to_string();
            }
            out.push_str(&text[..at]);
            out.push_str(&rest);
            out.push_str(eol);
        } else {
            out.push_str(&text[..indent]);
            out.push_str(open);
            out.push(' ');
            out.push_str(&text[indent..]);
            if let Some(c) = close {
                out.push(' ');
                out.push_str(c);
            }
            out.push_str(eol);
        }
    }
    out
}
