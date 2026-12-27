//! Makes the value of a script's last expression its result, as a REPL does. The last
//! statement is found without a parser, so the rewrite is conservative: it happens only
//! where the statement boundary is certain, and the caller discards a rewrite that does
//! not compile.

use super::tokenizer::{SlashAfterCloser, Token, TokenKind, tokenize};
use std::collections::{HashMap, HashSet};

/// Words that start a statement which is not an expression.
const STATEMENT_WORDS: &[&str] = &[
    "const", "let", "var", "using", "if", "else", "for", "while", "do", "switch", "case",
    "default", "try", "catch", "finally", "throw", "return", "break", "continue", "function",
    "class", "import", "export", "enum", "debugger", "with",
];
/// Statement words only before a name (`type A = ...`).
const CONTEXTUAL_WORDS: &[&str] = &[
    "type",
    "interface",
    "declare",
    "namespace",
    "module",
    "abstract",
    "async",
];
/// A line that starts with one of these continues the expression before it.
const CONTINUES: &[&str] = &["in", "of", "instanceof", "as", "satisfies"];
/// A line break after one of these (or of `CONTINUES`) does not end the statement.
const EXPECTS_MORE: &[&str] = &[
    "typeof", "await", "new", "void", "delete", "yield", "else", "do", "try", "finally", "const",
    "let", "var", "using", "throw", "case", "extends", "import", "export", "default", "async",
    "function", "class", "return",
];
/// A `{` after one of these opens a block that is a statement of its own.
const BLOCK_WORDS: &[&str] = &["else", "try", "finally", "do", "catch"];
/// `if (...)`: the statement after the `)` is the body, not a new statement.
const HEADERS: &[&str] = &["if", "for", "while", "with", "switch", "catch"];

struct Statements<'a> {
    code: &'a str,
    tokens: Vec<Token>,
    /// Depth before each token; a closer still belongs to what it closes.
    depths: Vec<usize>,
    /// The `)` tokens that close a control header.
    header_close: HashSet<usize>,
    /// The `}` tokens that end a statement (a loop, branch or function body).
    block_close: HashSet<usize>,
    open_of: HashMap<usize, usize>,
}

impl Statements<'_> {
    fn word(&self, index: Option<usize>) -> &str {
        index
            .and_then(|i| self.tokens.get(i))
            .filter(|t| t.kind == TokenKind::Id)
            .map_or("", |t| t.text.as_str())
    }

    fn punct(&self, index: Option<usize>, text: &str) -> bool {
        index
            .and_then(|i| self.tokens.get(i))
            .is_some_and(|t| t.is_punct(text))
    }

    /// Whether the `{` at `open` starts a block that is a statement of its own.
    fn opens_block(&self, open: usize) -> bool {
        let before = open.checked_sub(1);
        if BLOCK_WORDS.contains(&self.word(before)) {
            return true;
        }
        let Some(close) = before.filter(|_| self.punct(before, ")")) else {
            return false;
        };
        if self.header_close.contains(&close) {
            return true;
        }
        // `function name(...) {`, where `function` starts a statement.
        let Some(&params) = self.open_of.get(&close) else {
            return false;
        };
        let mut keyword = params.checked_sub(2);
        if self.punct(keyword, "*") {
            keyword = keyword.and_then(|k| k.checked_sub(1));
        }
        if self.word(params.checked_sub(1)).is_empty() || self.word(keyword) != "function" {
            return false;
        }
        let earlier = keyword.and_then(|k| k.checked_sub(1));
        earlier.is_none()
            || self.punct(earlier, ";")
            || self.punct(earlier, "}")
            || matches!(self.word(earlier), "async" | "export" | "default")
    }

    /// Whether a statement certainly starts at token `index`.
    fn starts_statement(&self, index: usize) -> bool {
        if self.depths[index] != 0 {
            return false;
        }
        let token = &self.tokens[index];
        let previous = &self.tokens[index - 1];
        if previous.is_punct(";") || self.block_close.contains(&(index - 1)) {
            return true;
        }
        if !self
            .code
            .get(previous.end..token.start)
            .is_some_and(|between| between.contains('\n'))
        {
            return false;
        }
        // Without a semicolon the line break ends the statement only when neither side
        // can continue.
        if matches!(token.kind, TokenKind::Punct | TokenKind::Regex)
            || self.code[token.start..].starts_with('`')
            || (token.kind == TokenKind::Id && CONTINUES.contains(&token.text.as_str()))
        {
            return false;
        }
        let word = previous.text.as_str();
        match previous.kind {
            TokenKind::Id => !EXPECTS_MORE.contains(&word) && !CONTINUES.contains(&word),
            TokenKind::Punct if word == ")" => !self.header_close.contains(&(index - 1)),
            TokenKind::Punct => word == "]" || word == "}",
            _ => true,
        }
    }
}

/// The byte range of the last expression statement.
fn last_expression(code: &str, slash: SlashAfterCloser) -> Option<(usize, usize)> {
    let mut found = Statements {
        code,
        tokens: tokenize(code, slash),
        depths: Vec::new(),
        header_close: HashSet::new(),
        block_close: HashSet::new(),
        open_of: HashMap::new(),
    };
    let mut depth = 0usize;
    let mut opens = Vec::new();
    for index in 0..found.tokens.len() {
        found.depths.push(depth);
        let token = &found.tokens[index];
        if token.kind != TokenKind::Punct {
            continue;
        }
        if matches!(token.text.as_str(), "(" | "[" | "{" | "${") {
            depth += 1;
            opens.push(index);
        } else if matches!(token.text.as_str(), ")" | "]" | "}") {
            let open = opens.pop()?;
            depth -= 1;
            let paren = token.text == ")";
            let brace = token.text == "}";
            found.open_of.insert(index, open);
            let before = found.word(open.checked_sub(1));
            if paren
                && (HEADERS.contains(&before)
                    || (before == "await" && found.word(open.checked_sub(2)) == "for"))
            {
                found.header_close.insert(index);
            }
            if brace && found.tokens[open].is_punct("{") && found.opens_block(open) {
                found.block_close.insert(index);
            }
        }
    }
    if depth != 0 {
        return None;
    }

    let mut last = found.tokens.len().checked_sub(1)?;
    while found.depths[last] == 0 && found.tokens[last].is_punct(";") {
        last = last.checked_sub(1)?;
    }
    let mut first = last;
    while first > 0 && !found.starts_statement(first) {
        first -= 1;
    }

    let head = &found.tokens[first];
    if head.is_punct("@") {
        return None;
    }
    // `{ a: 1 }` alone on the last line is offered as an object literal, as a REPL reads it.
    if head.is_punct("{") && found.open_of.get(&last) != Some(&first) {
        return None;
    }
    if head.kind == TokenKind::Id {
        if STATEMENT_WORDS.contains(&head.text.as_str()) {
            return None;
        }
        let next = found.tokens.get(first + 1);
        if CONTEXTUAL_WORDS.contains(&head.text.as_str())
            && next.is_some_and(|n| n.kind == TokenKind::Id)
            && first < last
        {
            return None;
        }
        // A label.
        if next.is_some_and(|n| n.is_punct(":")) && first < last {
            return None;
        }
    }
    Some((head.start, found.tokens[last].end))
}

/// The script with its last expression returned, most likely reading first; empty when
/// the last statement is not an expression.
pub fn result_expressions(code: &str) -> Vec<String> {
    let mut rewrites: Vec<String> = Vec::new();
    for slash in [SlashAfterCloser::Division, SlashAfterCloser::Regex] {
        let Some((start, end)) = last_expression(code, slash) else {
            continue;
        };
        let rewrite = format!(
            "{}return ({}){}",
            &code[..start],
            &code[start..end],
            &code[end..]
        );
        if !rewrites.contains(&rewrite) {
            rewrites.push(rewrite);
        }
    }
    rewrites
}

#[cfg(test)]
#[path = "tests/result.rs"]
mod tests;
