//! Splits TypeScript into tokens, dropping comments and keeping string contents only
//! as `Str` tokens, so text inside strings and comments never looks like code.
//! Template substitutions are tokenized as code.

use regex::Regex;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Id,
    Str,
    Tmpl,
    Num,
    Regex,
    Punct,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub text: String,
    /// Byte offsets of the token in the source; template pieces share their opener's start.
    pub start: usize,
    pub end: usize,
}

impl Token {
    pub(crate) fn is_punct(&self, text: &str) -> bool {
        self.kind == TokenKind::Punct && self.text == text
    }
}

/// A `/` after `)` or `}` is ambiguous without parsing (`(a) / b` divides,
/// `if (a) /re/.test(b)` starts a regular expression), and misreading it can hide code
/// inside a bogus string or regex. This says how to read it; the scan reads both ways.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlashAfterCloser {
    Division,
    Regex,
}

/// Identifier characters, including `\uXXXX` / `\u{X}` escapes, which name the same
/// identifier as the plain letters.
static IDENTIFIER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:[\p{ID_Continue}$\x{200c}\x{200d}]|\\u[0-9a-fA-F]{4}|\\u\{[0-9a-fA-F]+\})+")
        .expect("pattern")
});
static IDENTIFIER_START: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\p{ID_Start}$_]").expect("pattern"));
static CODE_POINT_ESCAPE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\\(?:u\{[0-9a-fA-F]+\}|u[0-9a-fA-F]{4})").expect("pattern"));

/// Keywords after which `/` starts a regular expression.
const REGEX_AFTER: [&str; 6] = ["return", "typeof", "case", "in", "of", "yield"];

/// UTF-16 text, so that an escaped surrogate pair joins as it does in JavaScript.
#[derive(Default)]
struct Text(Vec<u16>);

impl Text {
    fn push(&mut self, c: char) {
        self.0.extend_from_slice(c.encode_utf16(&mut [0; 2]));
    }

    fn finish(&self) -> String {
        String::from_utf16_lossy(&self.0)
    }
}

fn hex(digits: &str) -> Option<u32> {
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    // As `Math.min(parseInt(digits, 16), 0x10ffff)`.
    Some(digits.chars().fold(0u32, |value, digit| {
        (value.saturating_mul(16))
            .saturating_add(digit.to_digit(16).unwrap_or(0))
            .min(0x10ffff)
    }))
}

/// Decodes the escape at `source[at]` (a backslash) into `out`; the index after it.
fn read_escape(source: &str, at: usize, out: &mut Text) -> usize {
    let after = &source[at + 1..];
    let Some(next) = after.chars().next() else {
        return at + 2;
    };
    let mut code = |digits: Option<&str>, end: usize| -> Option<usize> {
        let value = hex(digits?)?;
        match char::from_u32(value) {
            Some(c) => out.push(c),
            // A lone surrogate.
            None => out.0.push(value as u16),
        }
        Some(end)
    };
    // Empty when the escaped character is longer than one byte.
    let rest = source.get(at + 2..).unwrap_or("");
    let decoded = match next {
        'u' if rest.starts_with('{') => rest
            .find('}')
            .and_then(|close| code(rest.get(1..close), at + 2 + close + 1)),
        'u' => code(source.get(at + 2..at + 6), at + 6),
        'x' => code(source.get(at + 2..at + 4), at + 4),
        _ => None,
    };
    if let Some(end) = decoded {
        return end;
    }
    if after.starts_with("\r\n") {
        return at + 3;
    }
    if next == '\n' || next == '\r' {
        return at + 2;
    }
    out.push(match next {
        'n' => '\n',
        't' => '\t',
        'r' => '\r',
        'b' => '\u{8}',
        'f' => '\u{c}',
        'v' => '\u{b}',
        '0' => '\0',
        other => other,
    });
    at + 1 + next.len_utf8()
}

fn decode_escapes(text: &str) -> String {
    if !text.contains('\\') {
        return text.to_string();
    }
    let mut out = Text::default();
    let mut end = 0;
    for found in CODE_POINT_ESCAPE.find_iter(text) {
        out.0.extend(text[end..found.start()].encode_utf16());
        read_escape(found.as_str(), 0, &mut out);
        end = found.end();
    }
    out.0.extend(text[end..].encode_utf16());
    out.finish()
}

struct Lexer<'a> {
    source: &'a str,
    tokens: Vec<Token>,
    /// Open braces; `true` for `${`.
    braces: Vec<bool>,
    at: usize,
    i: usize,
}

impl Lexer<'_> {
    fn peek(&self, offset: usize) -> Option<char> {
        self.source.get(self.i..)?.chars().nth(offset)
    }

    fn push(&mut self, kind: TokenKind, text: impl Into<String>) {
        self.tokens.push(Token {
            kind,
            text: text.into(),
            start: self.at,
            end: self.i.min(self.source.len()),
        });
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek(0)?;
        self.i += c.len_utf8();
        Some(c)
    }

    fn punct(&mut self, text: &str, length: usize) {
        self.i += length;
        self.push(TokenKind::Punct, text);
    }

    /// Template text up to the closing backtick or the next `${`.
    fn template_text(&mut self, continued: bool) {
        let mut text = Text::default();
        while let Some(c) = self.peek(0) {
            if c == '\\' {
                self.i = read_escape(self.source, self.i, &mut text).min(self.source.len());
            } else if c == '`' {
                self.i += 1;
                let kind = if continued {
                    TokenKind::Tmpl
                } else {
                    TokenKind::Str
                };
                self.push(kind, text.finish());
                return;
            } else if c == '$' && self.peek(1) == Some('{') {
                self.i += 2;
                self.push(TokenKind::Tmpl, text.finish());
                self.push(TokenKind::Punct, "${");
                self.braces.push(true);
                return;
            } else {
                text.push(c);
                self.i += c.len_utf8();
            }
        }
        self.push(TokenKind::Tmpl, text.finish());
    }

    fn quoted(&mut self, quote: char) {
        let mut text = Text::default();
        self.i += 1;
        while let Some(c) = self.peek(0) {
            if c == quote || c == '\n' {
                break;
            }
            if c == '\\' {
                self.i = read_escape(self.source, self.i, &mut text).min(self.source.len());
            } else {
                text.push(c);
                self.i += c.len_utf8();
            }
        }
        self.i = (self.i + 1).min(self.source.len());
        self.push(TokenKind::Str, text.finish());
    }

    fn regular_expression(&mut self) {
        let mut in_class = false;
        self.i += 1;
        while let Some(c) = self.peek(0) {
            if !in_class && c == '/' {
                break;
            }
            match c {
                '\\' => {
                    self.bump();
                }
                '[' => in_class = true,
                ']' => in_class = false,
                '\n' => break,
                _ => {}
            }
            self.bump();
        }
        self.bump();
        while self
            .peek(0)
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            self.i += 1;
        }
        self.push(TokenKind::Regex, "");
    }

    fn starts_regex(&self, slash: SlashAfterCloser) -> bool {
        let Some(previous) = self.tokens.last() else {
            return true;
        };
        match previous.kind {
            TokenKind::Id => REGEX_AFTER.contains(&previous.text.as_str()),
            TokenKind::Punct => match previous.text.as_str() {
                "]" => false,
                ")" | "}" => slash == SlashAfterCloser::Regex,
                _ => true,
            },
            _ => false,
        }
    }
}

pub fn tokenize(source: &str, slash: SlashAfterCloser) -> Vec<Token> {
    let mut lexer = Lexer {
        source,
        tokens: Vec::new(),
        braces: Vec::new(),
        at: 0,
        i: 0,
    };
    while let Some(c) = lexer.peek(0) {
        let next = lexer.peek(1);
        lexer.at = lexer.i;
        let rest = &source[lexer.i..];
        if nerve_compat::text::is_whitespace(c) {
            lexer.i += c.len_utf8();
        } else if rest.starts_with("//") {
            lexer.i += rest.find('\n').unwrap_or(rest.len());
        } else if let Some(comment) = rest.strip_prefix("/*") {
            lexer.i += comment.find("*/").map_or(rest.len(), |end| end + 4);
        } else if c == '"' || c == '\'' {
            lexer.quoted(c);
        } else if c == '`' {
            lexer.i += 1;
            lexer.template_text(false);
        } else if IDENTIFIER_START.is_match(rest) || (c == '\\' && next == Some('u')) {
            if let Some(found) = IDENTIFIER.find(rest) {
                lexer.i += found.end();
                lexer.push(TokenKind::Id, decode_escapes(found.as_str()));
            } else {
                lexer.punct("\\", 1);
            }
        } else if c.is_ascii_digit() {
            while lexer
                .peek(0)
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
            {
                lexer.i += 1;
            }
            let text = &source[lexer.at..lexer.i];
            lexer.push(TokenKind::Num, text);
        } else if c == '/' && lexer.starts_regex(slash) {
            lexer.regular_expression();
        } else if c == '?'
            && next == Some('.')
            && !lexer.peek(2).is_some_and(|d| d.is_ascii_digit())
        {
            lexer.punct(".", 2);
        } else if rest.starts_with("...") {
            lexer.punct("...", 3);
        } else if c == '{' {
            lexer.braces.push(false);
            lexer.punct("{", 1);
        } else if c == '}' {
            lexer.punct("}", 1);
            if lexer.braces.pop() == Some(true) {
                lexer.template_text(true);
            }
        } else {
            let text = &source[lexer.i..lexer.i + c.len_utf8()];
            lexer.punct(text, c.len_utf8());
        }
    }
    lexer.tokens
}
