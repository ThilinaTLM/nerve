use crate::compat_js::ShellEntry;

const SEGMENT_SEPARATORS: &[&str] = &["|", "||", "&&", ";"];

fn operator(entry: Option<&ShellEntry>) -> Option<&str> {
    match entry {
        Some(ShellEntry::Operator { op, .. }) => Some(op),
        _ => None,
    }
}

fn word(entry: Option<&ShellEntry>) -> Option<&str> {
    match entry {
        Some(ShellEntry::Word(word)) => Some(word),
        _ => None,
    }
}

/// Splits a command at the newlines that end one, as bash does: not inside quotes, not
/// after a backslash. Comments and blank lines are removed, and a `#` inside a word is
/// escaped because `shell-quote` would read it as a comment.
pub fn split_command_lines(command: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    // `$'` (stored as `$`) is bash ANSI-C quoting: a backslash escapes inside it.
    let mut quote: Option<char> = None;
    let mut word_start = true;
    let mut chars = command.chars().peekable();
    let end_line = |line: &mut String, lines: &mut Vec<String>| {
        if !nerve_compat::text::trim(line).is_empty() {
            lines.push(std::mem::take(line));
        }
        line.clear();
    };

    while let Some(c) = chars.next() {
        if c == '\\' && quote != Some('\'') {
            match chars.next() {
                Some('\n') => {}
                next => {
                    line.push(c);
                    line.extend(next);
                    word_start = false;
                }
            }
        } else if let Some(open) = quote {
            line.push(c);
            if c == if open == '"' { '"' } else { '\'' } {
                quote = None;
            }
        } else if c == '\n' {
            end_line(&mut line, &mut lines);
            word_start = true;
        } else if c == '#' && word_start {
            while chars.next_if(|next| *next != '\n').is_some() {}
        } else {
            if c == '"' || c == '\'' {
                quote = Some(c);
            }
            // `$#` and `${#name}` are parameters, which `shell-quote` reads itself.
            if c == '#' && !(line.ends_with('$') || line.ends_with("${")) {
                line.push('\\');
            }
            line.push(c);
            if c == '$'
                && let Some(next) = chars.next_if_eq(&'\'')
            {
                quote = Some('$');
                line.push(next);
            }
            word_start = nerve_compat::text::is_whitespace(c) || ";|&()<>".contains(c);
        }
    }
    end_line(&mut line, &mut lines);
    lines
}

/// `$(` or a backtick outside single quotes.
pub fn has_command_substitution(command: &str) -> bool {
    let (mut single, mut double, mut escaped) = (false, false, false);
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        if escaped {
            escaped = false;
        } else if c == '\\' && double {
            escaped = true;
        } else if c == '\'' && !double {
            single = !single;
        } else if c == '"' && !single {
            double = !double;
        } else if !single && (c == '`' || (c == '$' && chars.peek() == Some(&'('))) {
            return true;
        }
    }
    false
}

/// Subshells, process substitution, here-strings and background jobs.
pub fn has_unsafe_constructs(entries: &[ShellEntry]) -> bool {
    entries.iter().enumerate().any(|(i, entry)| {
        match operator(Some(entry)) {
            Some("<(" | ">(" | "(" | ")" | "<<<") => true,
            // `&>/dev/null` of a shell that reads it as `&` and `>`.
            Some("&") => {
                !(operator(entries.get(i + 1)) == Some(">")
                    && word(entries.get(i + 2)) == Some("/dev/null"))
            }
            _ => false,
        }
    })
}

/// A redirect that reads or writes a file.
pub fn has_unsafe_redirects(entries: &[ShellEntry]) -> bool {
    let mut i = 0;
    while i < entries.len() {
        match operator(entries.get(i)) {
            Some(">" | ">>") => {
                if word(entries.get(i + 1)) != Some("/dev/null") {
                    return true;
                }
                i += 1;
            }
            Some("<") => return true,
            Some(">&") => {
                let descriptor = word(entries.get(i + 1)).is_some_and(|target| {
                    target.len() == 1 && target.as_bytes()[0].is_ascii_digit()
                });
                if !descriptor {
                    return true;
                }
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }
    false
}

/// Syntax that must not be labelled read-only, beyond the two checks above.
pub fn has_unlabellable_syntax(entries: &[ShellEntry]) -> bool {
    let mut segment_start = true;
    for (i, entry) in entries.iter().enumerate() {
        if matches!(entry, ShellEntry::Comment { .. }) {
            continue;
        }
        let op = operator(Some(entry));
        match op {
            // A glob as the command name runs whatever file it matches.
            Some("glob") if segment_start => return true,
            Some(";;" | ";;&" | ";&" | "|&" | "<<" | "<<-" | "<>" | "<&") => return true,
            Some(">|" | "&>" | "&>>") if word(entries.get(i + 1)) != Some("/dev/null") => {
                return true;
            }
            _ => {}
        }
        segment_start = op.is_some_and(|op| SEGMENT_SEPARATORS.contains(&op));
    }
    false
}

/// The words of each command, without globs, comments and redirect operators.
pub fn extract_segments(entries: &[ShellEntry]) -> Vec<Vec<String>> {
    let mut segments = vec![Vec::new()];
    for entry in entries {
        match entry {
            ShellEntry::Word(word) => {
                if let Some(segment) = segments.last_mut() {
                    segment.push(word.clone());
                }
            }
            ShellEntry::Operator { op, .. } => {
                if SEGMENT_SEPARATORS.contains(&op.as_str())
                    && segments.last().is_some_and(|s: &Vec<String>| !s.is_empty())
                {
                    segments.push(Vec::new());
                }
            }
            ShellEntry::Comment { .. } => {}
        }
    }
    segments.retain(|segment| !segment.is_empty());
    segments
}
