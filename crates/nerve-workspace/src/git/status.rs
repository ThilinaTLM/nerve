//! `git status --porcelain=v2` output.

use nerve_contracts::GitFileChange;

pub(crate) fn status_code(code: Option<char>) -> String {
    match code {
        Some(code @ ('M' | 'A' | 'D' | 'R' | 'C' | 'U' | '?' | '!')) => code.to_string(),
        _ => " ".to_string(),
    }
}

fn change(path: &str, index: &str, worktree: &str) -> GitFileChange {
    GitFileChange {
        path: path.to_string(),
        renamed_from: None,
        index: index.to_string(),
        worktree: worktree.to_string(),
        staged: false,
        untracked: index == "?",
    }
}

/// The path is everything after `skip` space-separated fields.
fn after(line: &str, skip: usize) -> &str {
    line.splitn(skip + 1, ' ').nth(skip).unwrap_or("")
}

pub fn parse_porcelain_v2(stdout: &str) -> Vec<GitFileChange> {
    let mut files = Vec::new();
    for line in stdout.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let xy = line.split(' ').nth(1);
        match line.chars().next() {
            Some(kind @ ('1' | '2')) => {
                let mut codes = xy.unwrap_or("..").chars();
                let (index, worktree) = (codes.next(), codes.next());
                let rest = after(line, if kind == '1' { 8 } else { 9 });
                let (path, renamed_from) = match rest.split_once('\t') {
                    Some((path, from)) if kind == '2' => (path, Some(from)),
                    _ => (rest, None),
                };
                let mut file = change(path, &status_code(index), &status_code(worktree));
                file.staged = !matches!(index, None | Some('.' | ' '));
                file.renamed_from = renamed_from
                    .filter(|from| !from.is_empty())
                    .map(str::to_string);
                files.push(file);
            }
            Some('u') => {
                let mut codes = xy.unwrap_or("UU").chars();
                let (index, worktree) = (codes.next(), codes.next());
                files.push(change(
                    after(line, 10),
                    &status_code(index.or(Some('U'))),
                    &status_code(worktree.or(Some('U'))),
                ));
            }
            Some(kind @ ('?' | '!')) => {
                let code = kind.to_string();
                files.push(change(line.get(2..).unwrap_or(""), &code, &code));
            }
            _ => {}
        }
    }
    files
}

#[cfg(test)]
#[path = "tests/status.rs"]
mod tests;
