use nerve_compat::text;

pub fn is_env_assignment(token: &str) -> bool {
    let Some((name, _)) = token.split_once('=') else {
        return false;
    };
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub fn strip_env_assignments(tokens: &[String]) -> &[String] {
    let start = tokens.iter().position(|token| !is_env_assignment(token));
    &tokens[start.unwrap_or(tokens.len())..]
}

/// `path.win32.basename(command.trim())`: both separators, and a drive letter is not a name.
pub fn normalize_command_name(command: &str) -> &str {
    let mut rest = text::trim(command);
    if rest.len() >= 2 && rest.as_bytes()[0].is_ascii_alphabetic() && rest.as_bytes()[1] == b':' {
        rest = &rest[2..];
    }
    let rest = rest.trim_end_matches(['/', '\\']);
    rest.rsplit(['/', '\\']).next().unwrap_or(rest)
}

fn root(tokens: &[String]) -> &str {
    tokens
        .first()
        .map_or("", |token| normalize_command_name(token))
}

fn skip_options(tokens: &[String]) -> &[String] {
    let start = tokens.iter().position(|token| !token.starts_with('-'));
    &tokens[start.unwrap_or(tokens.len())..]
}

fn tail(tokens: &[String], from: usize) -> &[String] {
    &tokens[from.min(tokens.len())..]
}

/// The command behind `env`, `timeout` and the other wrappers.
pub fn unwrap_command_tokens(tokens: &[String]) -> &[String] {
    let mut current = tokens;
    for _ in 0..5 {
        current = match root(current) {
            "env" => {
                let mut index = 1;
                while let Some(token) = current.get(index) {
                    if matches!(token.as_str(), "-u" | "--unset" | "-S") {
                        index += 2;
                    } else if token.starts_with('-') || is_env_assignment(token) {
                        index += 1;
                    } else {
                        break;
                    }
                }
                tail(current, index)
            }
            "timeout" => tail(skip_options(tail(current, 1)), 1),
            "nice" => {
                let mut index = 1;
                match current.get(index).map(String::as_str) {
                    Some("-n") => index += 2,
                    Some(option) if option.starts_with("-n") => index += 1,
                    _ => {}
                }
                while current.get(index).is_some_and(|t| t.starts_with('-')) {
                    index += 1;
                }
                tail(current, index)
            }
            "command" | "nohup" | "time" => skip_options(tail(current, 1)),
            _ => break,
        };
    }
    current
}

/// Where the command that `xargs` runs starts.
pub fn xargs_command_index(tokens: &[String]) -> Option<usize> {
    let mut i = 1;
    while let Some(token) = tokens.get(i) {
        match token.as_str() {
            "-E" | "-I" | "-L" | "-P" | "-d" | "-n" | "-s" => i += 2,
            option if option.starts_with('-') => i += 1,
            _ => return Some(i),
        }
    }
    None
}
