use super::wrappers::normalize_command_name;

/// When a git subcommand only reads.
struct Rule {
    /// Permitted first positional argument (`""`: none).
    forms: Option<&'static [&'static str]>,
    /// Rejected first positional arguments (mutating sub-forms).
    deny_forms: &'static [&'static str],
    /// Every flag must be one of these.
    only_flags: Option<&'static [&'static str]>,
    /// At least one of these flags is required.
    require_any: Option<&'static [&'static str]>,
    /// With positionals, one of these flags is required (`branch`, `tag`).
    list_flags: Option<&'static [&'static str]>,
}

const ANY: Rule = Rule {
    forms: None,
    deny_forms: &[],
    only_flags: None,
    require_any: None,
    list_flags: None,
};

fn rule(subcommand: &str) -> Option<Rule> {
    Some(match subcommand {
        "status" | "log" | "diff" | "show" | "version" | "shortlog" | "describe" | "blame"
        | "rev-parse" | "ls-files" | "ls-tree" | "grep" | "show-ref" | "merge-base"
        | "name-rev" | "for-each-ref" => ANY,
        // `git reflog <ref>` is `show <ref>`; only expire/delete mutate.
        "reflog" => Rule {
            deny_forms: &["expire", "delete"],
            ..ANY
        },
        "cat-file" => Rule {
            only_flags: Some(&["-p", "-t", "-s", "-e"]),
            ..ANY
        },
        "branch" => Rule {
            only_flags: Some(&[
                "--list",
                "-l",
                "--contains",
                "--no-contains",
                "--merged",
                "--no-merged",
                "--points-at",
                "-a",
                "-r",
                "--show-current",
                "-v",
                "-vv",
                "--sort",
                "--format",
            ]),
            list_flags: Some(&[
                "--list",
                "-l",
                "--contains",
                "--no-contains",
                "--merged",
                "--no-merged",
                "--points-at",
            ]),
            ..ANY
        },
        "tag" => Rule {
            only_flags: Some(&[
                "--list",
                "-l",
                "--contains",
                "--no-contains",
                "--merged",
                "--no-merged",
                "--points-at",
                "-n",
                "--sort",
                "--format",
            ]),
            list_flags: Some(&[
                "--list",
                "-l",
                "--contains",
                "--no-contains",
                "--merged",
                "--no-merged",
                "--points-at",
                "-n",
            ]),
            ..ANY
        },
        "remote" => Rule {
            forms: Some(&["", "show", "get-url"]),
            only_flags: Some(&["-v", "--verbose"]),
            ..ANY
        },
        "config" => Rule {
            only_flags: Some(&[
                "--get",
                "--get-all",
                "--get-regexp",
                "--list",
                "-l",
                "--name-only",
                "--show-origin",
                "--local",
                "--global",
                "--system",
                "--worktree",
                "--type",
                "--default",
                "-z",
                "--null",
            ]),
            require_any: Some(&["--get", "--get-all", "--get-regexp", "--list", "-l"]),
            ..ANY
        },
        "worktree" => Rule {
            forms: Some(&["list"]),
            ..ANY
        },
        "stash" => Rule {
            forms: Some(&["list", "show"]),
            ..ANY
        },
        _ => return None,
    })
}

/// Flags that run a program or write a file; rejected for every subcommand.
fn is_denied_everywhere(arg: &str) -> bool {
    ["--output", "--open-files-in-pager", "--exec-path"]
        .iter()
        .any(|flag| {
            arg.strip_prefix(flag)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('='))
        })
        || arg == "--ext-diff"
        || arg.starts_with("-O")
}

fn flag_name(arg: &str) -> &str {
    arg.split_once('=').map_or(arg, |(name, _)| name)
}

/// `-n5`.
fn is_numbered_n(flag: &str) -> bool {
    flag.strip_prefix("-n")
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
}

/// `None` if a global option is not in the safe set.
fn subcommand_index(tokens: &[String]) -> Option<usize> {
    let mut i = 1;
    while let Some(token) = tokens.get(i) {
        let token = token.as_str();
        if matches!(token, "-C" | "--git-dir" | "--work-tree" | "--namespace") {
            i += 2;
        } else if matches!(
            token,
            "--no-pager" | "--paginate" | "--no-optional-locks" | "--bare"
        ) || ["--git-dir=", "--work-tree=", "--namespace="]
            .iter()
            .any(|prefix| token.starts_with(prefix))
        {
            i += 1;
        } else {
            return (!token.starts_with('-')).then_some(i);
        }
    }
    None
}

pub fn is_read_only_git_invocation(tokens: &[String]) -> bool {
    if tokens
        .first()
        .is_none_or(|t| normalize_command_name(t) != "git")
    {
        return false;
    }
    if tokens.len() == 2 && tokens[1] == "--version" {
        return true;
    }
    let Some(index) = subcommand_index(tokens) else {
        return false;
    };
    let Some(rule) = rule(&tokens[index]) else {
        return false;
    };
    let args = &tokens[index + 1..];
    if args.iter().any(|arg| is_denied_everywhere(arg)) {
        return false;
    }
    let flags: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|arg| arg.starts_with('-') && *arg != "--")
        .collect();
    let positionals: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|arg| !arg.starts_with('-'))
        .collect();
    let first = positionals.first().copied().unwrap_or("");
    if rule.forms.is_some_and(|forms| !forms.contains(&first)) || rule.deny_forms.contains(&first) {
        return false;
    }
    if let Some(only) = rule.only_flags {
        let allowed = |flag: &str| {
            only.contains(&flag_name(flag))
                || (only.contains(&"-n") && is_numbered_n(flag))
                || (only.contains(&"-v") && flag.len() > 1 && flag[1..].bytes().all(|b| b == b'v'))
        };
        if !flags.iter().all(|flag| allowed(flag)) {
            return false;
        }
    }
    if let Some(required) = rule.require_any
        && !flags.iter().any(|flag| required.contains(&flag_name(flag)))
    {
        return false;
    }
    // `git branch <name>` and `git tag <name>` create refs unless listing.
    if let Some(list) = rule.list_flags
        && !positionals.is_empty()
        && !flags
            .iter()
            .any(|flag| list.contains(&flag_name(flag)) || is_numbered_n(flag))
    {
        return false;
    }
    true
}
