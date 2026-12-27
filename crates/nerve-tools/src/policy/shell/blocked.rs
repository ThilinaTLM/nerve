//! Commands that write, run other code or do not end by themselves.

use std::sync::LazyLock;

use nerve_compat::regex::Regex;
use nerve_compat::text;

use super::git::is_read_only_git_invocation;
use super::wrappers::{
    normalize_command_name, strip_env_assignments, unwrap_command_tokens, xargs_command_index,
};

const BLOCKED_ROOTS: &[&str] = &[
    "chmod", "chgrp", "chown", "code", "cp", "dash", "dd", "doas", "emacs", "eval", "exec", "fish",
    "function", "kill", "killall", "ln", "mkdir", "mkfs", "mount", "mv", "nano", "pkill", "rm",
    "rmdir", "sh", "shred", "sudo", "tee", "touch", "truncate", "umount", "vi", "vim", "zsh",
];
const INTERPRETERS: &[&str] = &["deno", "node", "perl", "php", "python", "python3", "ruby"];
const WRITE_OR_WATCH_FLAGS: &[&str] = &[
    "--fix",
    "--update-snapshot",
    "--updateSnapshot",
    "--watch",
    "--watch-all",
    "--watchAll",
    "--write",
];
const PACKAGE_MANAGERS: &[&str] = &[
    "bun", "cargo", "corepack", "gem", "just", "make", "npm", "npx", "pip", "pip3", "pnpm", "task",
    "yarn",
];
const SYSTEM_PACKAGE_MANAGERS: &[&str] = &["apt", "apt-get", "brew", "dnf", "yum"];
const MUTATING_SUBCOMMANDS: &[&str] = &[
    "add",
    "audit",
    "autoclean",
    "autoremove",
    "ci",
    "clean",
    "create",
    "dedupe",
    "deploy",
    "dist-upgrade",
    "dlx",
    "doctor",
    "fix",
    "i",
    "import",
    "init",
    "install",
    "link",
    "pack",
    "patch",
    "patch-commit",
    "prune",
    "publish",
    "purge",
    "rebuild",
    "release",
    "remove",
    "rm",
    "set",
    "set-script",
    "unlink",
    "uninstall",
    "up",
    "update",
    "upgrade",
    "version",
];
const PACKAGE_VALUE_FLAGS: &[&str] = &[
    "--config",
    "--dir",
    "--filter",
    "--global-dir",
    "--prefix",
    "--project",
    "--registry",
    "--store-dir",
    "--workspace",
    "-C",
    "-F",
    "-w",
];

fn root(tokens: &[String]) -> &str {
    tokens
        .first()
        .map_or("", |token| normalize_command_name(token))
}

fn any(tokens: &[String], list: &[&str]) -> bool {
    tokens.iter().any(|token| list.contains(&token.as_str()))
}

pub fn is_blocked_segment(tokens: &[String]) -> bool {
    let unwrapped = unwrap_command_tokens(strip_env_assignments(tokens));
    if unwrapped.is_empty() {
        return false;
    }
    let root = root(unwrapped);
    if root == "xargs" {
        return xargs_command_index(unwrapped)
            .is_some_and(|index| is_blocked_segment(&unwrapped[index..]));
    }
    BLOCKED_ROOTS.contains(&root)
        || is_long_running(unwrapped)
        || (root == "git" && !is_read_only_git_invocation(unwrapped))
        || is_blocked_package_manager(unwrapped)
        || is_blocked_system_package_manager(unwrapped)
        || is_blocked_by_options(unwrapped)
}

fn is_long_running(tokens: &[String]) -> bool {
    match root(tokens) {
        "less" | "more" | "sleep" | "top" | "htop" | "watch" | "yes" => true,
        "tail" => any(tokens, &["-f", "--follow"]),
        "ping" => !tokens.iter().any(|t| t == "--count" || t.starts_with("-c")),
        _ => false,
    }
}

fn has_write_or_watch_flag(tokens: &[String]) -> bool {
    tokens.iter().any(|token| {
        WRITE_OR_WATCH_FLAGS.contains(&token.as_str())
            || ["--fix=", "--watch=", "--write="]
                .iter()
                .any(|prefix| token.starts_with(prefix))
    })
}

fn is_blocked_by_options(tokens: &[String]) -> bool {
    let root = root(tokens);
    if has_write_or_watch_flag(tokens) {
        return true;
    }
    if matches!(root, "find" | "fd") {
        return any(
            tokens,
            &[
                "-X",
                "-delete",
                "-exec",
                "-execdir",
                "-ok",
                "-okdir",
                "-x",
                "--exec",
                "--exec-batch",
            ],
        );
    }
    if matches!(root, "sed" | "perl") && tokens.iter().any(|t| t == "-i" || t.starts_with("-i.")) {
        return true;
    }
    if matches!(root, "curl" | "wget") && is_blocked_download(tokens) {
        return true;
    }
    if INTERPRETERS.contains(&root) {
        if tokens.iter().any(|t| t == "-c" || t.starts_with("-e")) {
            return true;
        }
        let module = tokens.iter().position(|t| t == "-m");
        if let Some(index) = module
            && matches!(
                tokens.get(index + 1).map(String::as_str),
                Some("pip" | "pip3")
            )
        {
            return is_blocked_segment(&tokens[index + 1..]);
        }
    }
    false
}

/// `curl` or `wget` that writes a file or sends data.
fn is_blocked_download(tokens: &[String]) -> bool {
    tokens.iter().enumerate().skip(1).any(|(i, token)| {
        let token = token.as_str();
        if matches!(token, "--output" | "--remote-name")
            || ["-O", "-o", "--output="]
                .iter()
                .any(|prefix| token.starts_with(prefix))
        {
            return true;
        }
        let method = if matches!(token, "-X" | "--request") {
            tokens.get(i + 1).map(String::as_str)
        } else {
            token
                .strip_prefix("-X")
                .or_else(|| token.strip_prefix("--request="))
        };
        if let Some(method) = method.filter(|method| !method.is_empty())
            && !["GET", "HEAD", "OPTIONS"].contains(&text::to_upper_case(method).as_str())
        {
            return true;
        }
        matches!(
            token,
            "-d" | "-F" | "--data" | "--data-raw" | "--form" | "--post-data"
        ) || ["--data=", "--data-raw=", "--form=", "--post-data="]
            .iter()
            .any(|prefix| token.starts_with(prefix))
    })
}

fn package_subcommand_index(tokens: &[String]) -> Option<usize> {
    let mut i = 1;
    while let Some(token) = tokens.get(i) {
        let token = token.as_str();
        if token == "--" {
            return None;
        }
        if PACKAGE_VALUE_FLAGS.contains(&token) {
            i += 2;
        } else if token.starts_with('-') {
            i += 1;
        } else {
            return Some(i);
        }
    }
    None
}

fn is_blocked_script_name(name: &str) -> bool {
    static PATTERN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            "(^|[:_-])(build|codegen|deploy|dev|fix|format|generate|install|preview|publish|release|serve|start|update|watch|write)([:_-]|$)",
        )
        .expect("the pattern is valid")
    });
    PATTERN.find(&text::to_lower_case(name)).is_some()
}

fn is_blocked_package_manager(tokens: &[String]) -> bool {
    let root = root(tokens);
    if !PACKAGE_MANAGERS.contains(&root) {
        return false;
    }
    if matches!(root, "npx" | "corepack") || has_write_or_watch_flag(tokens) {
        return true;
    }
    let Some(index) = package_subcommand_index(tokens) else {
        return false;
    };
    let subcommand = text::to_lower_case(&tokens[index]);
    let next_word = tokens[index + 1..]
        .iter()
        .position(|t| !t.starts_with('-'))
        .map(|offset| index + 1 + offset);
    if subcommand == "exec" {
        return next_word.is_some_and(|at| is_blocked_segment(&tokens[at..]));
    }
    if subcommand == "run" {
        return next_word.is_some_and(|at| is_blocked_script_name(&tokens[at]));
    }
    let mutating = MUTATING_SUBCOMMANDS.contains(&subcommand.as_str());
    if matches!(root, "pip" | "pip3" | "gem") {
        return mutating;
    }
    mutating || is_blocked_script_name(&subcommand)
}

fn is_blocked_system_package_manager(tokens: &[String]) -> bool {
    SYSTEM_PACKAGE_MANAGERS.contains(&root(tokens))
        && package_subcommand_index(tokens).is_some_and(|index| {
            MUTATING_SUBCOMMANDS.contains(&text::to_lower_case(&tokens[index]).as_str())
        })
}
