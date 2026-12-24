//! The reports of finished storage upgrades, in words (the web's
//! `upgrade-report-summary.ts`).

use nerve_client::contracts::{
    UpgradeReport, UpgradeReportSetAside, UpgradeReportSetAsideKind as Kind,
};

/// How many set-aside paths a group shows.
const EXAMPLES: usize = 3;

fn count(n: usize, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}

/// A notice in the bell's list.
#[derive(Debug, PartialEq, Eq)]
pub struct Headline {
    pub title: &'static str,
    pub description: String,
    /// Something was set aside or changed.
    pub issues: bool,
}

pub fn headline(reports: &[UpgradeReport]) -> Headline {
    let set_aside = || reports.iter().flat_map(|r| &r.set_aside);
    let conversations = set_aside().filter(|i| i.kind == Kind::Conversation).count();
    let files = set_aside().count() - conversations;
    let lost: u64 = losses(reports).iter().map(|(_, count)| count).sum();
    let parts: Vec<String> = [(conversations, "conversation"), (files, "settings file")]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, noun)| count(n, noun))
        .collect();
    let description = if !parts.is_empty() {
        format!("{} couldn't be upgraded", parts.join(" and "))
    } else if lost > 0 {
        format!("{} not fully upgraded", count(lost as usize, "item"))
    } else {
        return Headline {
            title: "Upgrade finished",
            description: "Nothing needed attention".into(),
            issues: false,
        };
    };
    Headline {
        title: "Upgrade finished with issues",
        description,
        issues: true,
    }
}

/// What was adjusted, and how often, merged across reports.
pub fn losses(reports: &[UpgradeReport]) -> Vec<(String, u64)> {
    let mut merged: Vec<(String, u64)> = Vec::new();
    for loss in reports.iter().flat_map(|r| &r.losses) {
        match merged.iter_mut().find(|(reason, _)| *reason == loss.reason) {
            Some((_, count)) => *count += loss.count,
            None => merged.push((loss.reason.clone(), loss.count)),
        }
    }
    merged
}

/// Set-aside items of one kind with the same reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    conversations: bool,
    pub reason: String,
    pub count: usize,
    /// Where the first few are kept.
    pub examples: Vec<String>,
}

impl Group {
    pub fn label(&self) -> String {
        let noun = if self.conversations {
            "conversation"
        } else {
            "settings file"
        };
        format!("{} couldn't be upgraded", count(self.count, noun))
    }
}

/// Bounded however many items share a failure.
pub fn groups(reports: &[UpgradeReport]) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for item in reports.iter().flat_map(|r| &r.set_aside) {
        let (conversations, reason) = (item.kind == Kind::Conversation, reason(item));
        let known = groups
            .iter()
            .position(|g| g.conversations == conversations && g.reason == reason);
        let ix = known.unwrap_or_else(|| {
            groups.push(Group {
                conversations,
                reason,
                count: 0,
                examples: Vec::new(),
            });
            groups.len() - 1
        });
        let group = &mut groups[ix];
        group.count += 1;
        if group.examples.len() < EXAMPLES {
            group.examples.push(item.quarantine_path.clone());
        }
    }
    groups
}

/// The reason without the paths in it, which differ for every item.
fn reason(item: &UpgradeReportSetAside) -> String {
    static PATH: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(^|[^A-Za-z0-9_])(?:[A-Za-z]:[\\/]|/)[^\s:;,]+:?\s*").unwrap()
    });
    PATH.replace_all(&item.reason, "$1").trim().to_string()
}

/// `path` without the Nerve home it is in.
pub fn in_home<'a>(path: &'a str, home: &str) -> &'a str {
    let home = home.trim_end_matches(['/', '\\']);
    // Windows paths differ in case and separators without meaning it.
    let windows = home.as_bytes().get(1) == Some(&b':') || home.starts_with(r"\\");
    let same = |a: u8, b: u8| {
        a == b
            || windows
                && (a.eq_ignore_ascii_case(&b) || matches!((a, b), (b'/' | b'\\', b'/' | b'\\')))
    };
    let inside = !home.is_empty()
        && path.len() > home.len() + 1
        && path.is_char_boundary(home.len())
        && path.bytes().zip(home.bytes()).all(|(a, b)| same(a, b));
    match inside.then(|| path[home.len()..].strip_prefix(['/', '\\'])) {
        Some(Some(rest)) => rest,
        _ => path,
    }
}

#[cfg(test)]
#[path = "tests/upgrade_report.rs"]
mod tests;
