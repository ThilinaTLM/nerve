//! What the Conversations panel lists: sections, search and the reference
//! tags under a title. A port of the web app's `conversation-list.ts`,
//! `conversation-search.ts` and `conversation-references.ts`, kept free of
//! UI so it can be tested.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::rc::Rc;

use chrono::{DateTime, Local, NaiveDate};
use nerve_client::contracts::{
    ConversationSummary, ConversationSummaryPendingInputVariant0Kind as PendingKind,
    ConversationSummaryReferencesItem as Reference,
    ConversationSummaryReferencesItemRelationship as Relationship,
};

use crate::activity::Indicator;

/// Stands in for an image in a title (`CONVERSATION_TITLE_IMAGE_MARKER`).
const IMAGE_MARKER: char = '\u{E002}';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionKey {
    Pinned,
    NeedsYou,
    Today,
    Yesterday,
    Previous7Days,
    Older,
    /// Search hits, best first.
    Results,
}

impl SectionKey {
    pub fn label(self) -> &'static str {
        match self {
            SectionKey::Pinned => "Pinned",
            SectionKey::NeedsYou => "Needs you",
            SectionKey::Today => "Today",
            SectionKey::Yesterday => "Yesterday",
            SectionKey::Previous7Days => "Previous 7 days",
            SectionKey::Older => "Older",
            SectionKey::Results => "Results",
        }
    }

    /// Older sections dim their titles so recent work stands out.
    pub fn faded(self) -> bool {
        matches!(self, SectionKey::Previous7Days | SectionKey::Older)
    }
}

pub struct Section {
    pub key: SectionKey,
    pub rows: Vec<Row>,
}

#[derive(Clone)]
pub struct Row {
    pub conversation: Rc<ConversationSummary>,
    /// Matched character indexes in [`plain_title`], while searching.
    pub highlight: Vec<usize>,
    /// The reference a search term matched, shown first.
    pub matched_reference: Option<String>,
}

impl Row {
    fn plain(conversation: Rc<ConversationSummary>) -> Self {
        Row {
            conversation,
            highlight: Vec::new(),
            matched_reference: None,
        }
    }
}

/// The title as text, with "(image)" for pasted images.
pub fn plain_title(title: &str) -> String {
    title.replace(IMAGE_MARKER, "(image)")
}

/// When the user last prompted (creation for a conversation never prompted).
pub fn last_prompt_at(c: &ConversationSummary) -> &str {
    c.last_user_message_at.as_deref().unwrap_or(&c.created_at)
}

/// Most recent prompt first; creation time and id keep the order stable.
fn by_last_prompt_desc(a: &ConversationSummary, b: &ConversationSummary) -> Ordering {
    last_prompt_at(b)
        .cmp(last_prompt_at(a))
        .then_with(|| b.created_at.cmp(&a.created_at))
        .then_with(|| b.id.cmp(&a.id))
}

/// The `count` conversations the user prompted last, newest first.
pub fn recent(conversations: &[ConversationSummary], count: usize) -> Vec<&ConversationSummary> {
    let mut recent: Vec<_> = conversations.iter().collect();
    recent.sort_by(|a, b| by_last_prompt_desc(a, b));
    recent.truncate(count);
    recent
}

/// 0 waiting on the user, 1 failed or stopped, 2 anything else.
fn attention_rank(c: &ConversationSummary) -> u8 {
    match Indicator::of(c) {
        Indicator::NeedsUser => 0,
        Indicator::Error | Indicator::Aborted => 1,
        _ => 2,
    }
}

fn local_date(timestamp: &str) -> Option<NaiveDate> {
    DateTime::parse_from_rfc3339(timestamp)
        .ok()
        .map(|t| t.with_timezone(&Local).date_naive())
}

pub fn date_section(c: &ConversationSummary, today: NaiveDate) -> SectionKey {
    let Some(day) = local_date(last_prompt_at(c)) else {
        return SectionKey::Older;
    };
    match (today - day).num_days() {
        d if d <= 0 => SectionKey::Today,
        1 => SectionKey::Yesterday,
        d if d <= 7 => SectionKey::Previous7Days,
        _ => SectionKey::Older,
    }
}

/// Pinned, then what needs the user, then by the day of the last prompt.
/// Within a day, open work comes before completed work. With
/// `hide_completed`, completed conversations drop out unless they wait on
/// the user.
pub fn sections(
    conversations: &[ConversationSummary],
    today: NaiveDate,
    hide_completed: bool,
) -> Vec<Section> {
    const ORDER: [SectionKey; 6] = [
        SectionKey::Pinned,
        SectionKey::NeedsYou,
        SectionKey::Today,
        SectionKey::Yesterday,
        SectionKey::Previous7Days,
        SectionKey::Older,
    ];
    let mut buckets: Vec<Vec<&ConversationSummary>> = vec![Vec::new(); ORDER.len()];
    for c in conversations {
        if hide_completed && c.completed_at.is_some() && attention_rank(c) != 0 {
            continue;
        }
        let key = if c.pinned_at.is_some() {
            SectionKey::Pinned
        } else if attention_rank(c) < 2 {
            SectionKey::NeedsYou
        } else {
            date_section(c, today)
        };
        buckets[ORDER.iter().position(|k| *k == key).unwrap()].push(c);
    }
    ORDER
        .into_iter()
        .zip(buckets)
        .filter(|(_, rows)| !rows.is_empty())
        .map(|(key, mut rows)| {
            rows.sort_by(|a, b| match key {
                SectionKey::Pinned => by_last_prompt_desc(a, b),
                SectionKey::NeedsYou => attention_rank(a)
                    .cmp(&attention_rank(b))
                    .then_with(|| by_last_prompt_desc(a, b)),
                _ => a
                    .completed_at
                    .is_some()
                    .cmp(&b.completed_at.is_some())
                    .then_with(|| by_last_prompt_desc(a, b)),
            });
            Section {
                key,
                rows: rows
                    .into_iter()
                    .map(|c| Row::plain(Rc::new(c.clone())))
                    .collect(),
            }
        })
        .collect()
}

// ---------- search ----------

struct TermMatch {
    score: f32,
    indexes: Vec<usize>,
    reference: Option<String>,
}

fn is_separator(c: char) -> bool {
    c.is_whitespace() || matches!(c, '-' | '_' | '/' | '.' | '(')
}

/// Substring first (word starts score higher); otherwise letters in order,
/// preferring consecutive runs and word starts. Scattered letters are noise.
fn fuzzy(text: &[char], term: &[char]) -> Option<TermMatch> {
    let is_start = |i: usize| i == 0 || is_separator(text[i - 1]);
    if let Some(at) = (0..=text.len().saturating_sub(term.len()))
        .find(|&i| text.len() >= term.len() && text[i..i + term.len()] == *term)
    {
        return Some(TermMatch {
            score: if is_start(at) { 55. } else { 45. },
            indexes: (at..at + term.len()).collect(),
            reference: None,
        });
    }
    if term.len() < 3 {
        return None;
    }
    let find = |ch: char, from: usize| (from..text.len()).find(|&i| text[i] == ch);
    let mut best: Option<(f32, Vec<usize>)> = None;
    let mut start = find(term[0], 0);
    while let Some(s) = start {
        let mut indexes = vec![s];
        let mut score = if is_start(s) { 4. } else { 0. };
        let mut ok = true;
        for &ch in &term[1..] {
            let prev = *indexes.last().unwrap();
            let i = if text.get(prev + 1) == Some(&ch) {
                score += 3.;
                Some(prev + 1)
            } else {
                let next = find(ch, prev + 1);
                let mut word_start = None;
                let mut j = next;
                while let Some(k) = j {
                    if is_start(k) {
                        word_start = Some(k);
                        break;
                    }
                    j = find(ch, k + 1);
                }
                let i = word_start.or(next);
                if i.is_some_and(is_start) {
                    score += 4.;
                }
                i
            };
            match i {
                Some(i) => indexes.push(i),
                None => {
                    ok = false;
                    break;
                }
            }
        }
        start = find(term[0], s + 1);
        if !ok {
            continue;
        }
        let spread = indexes.last().unwrap() - s;
        if spread > term.len() * 6 {
            continue;
        }
        score -= spread as f32 / 4.;
        if best.as_ref().is_none_or(|(b, _)| score > *b) {
            best = Some((score, indexes));
        }
    }
    let (score, indexes) = best?;
    let score = (10. + score).min(35.);
    (score >= 15.).then_some(TermMatch {
        score,
        indexes,
        reference: None,
    })
}

/// Words a status search matches: "failed", "done", "pinned", "needs", …
fn status_words(c: &ConversationSummary, indicator: Indicator) -> Vec<&'static str> {
    let mut words = vec![match indicator {
        Indicator::NeedsUser => match c.pending_input.as_ref().map(|p| &p.kind) {
            Some(PendingKind::UserInput) => "question",
            Some(PendingKind::PlanReview) => "plan",
            _ => "approval",
        },
        Indicator::Error => "failed",
        Indicator::Aborted => "stopped",
        Indicator::Running | Indicator::AwaitingAsync => "running",
        Indicator::ResultReady => "finished",
        Indicator::Completed => "done",
        Indicator::Idle => "",
    }];
    if c.completed_at.is_some() {
        words.push("done");
    }
    if c.pinned_at.is_some() {
        words.push("pinned");
    }
    if indicator.needs_attention() {
        words.extend(["needs", "attention"]);
    }
    if indicator == Indicator::Error {
        words.push("error");
    }
    if indicator == Indicator::ResultReady {
        words.extend(["needs", "attention", "ready", "review"]);
    }
    words
}

/// The repository part of a resource key (`github.com/owner/repo#12`).
pub fn repository_key(r: &Reference) -> &str {
    r.resource_key
        .rsplit_once('#')
        .map_or(r.resource_key.as_str(), |(repo, _)| repo)
}

/// `#12`, `owner/repo#12` or an https pull/issue URL.
fn parse_reference_term(term: &str) -> Option<(String, Option<String>, Option<String>)> {
    let strip = |n: &str| {
        let n = n.trim_start_matches('0');
        if n.is_empty() {
            "0".into()
        } else {
            n.to_string()
        }
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let number = term.strip_prefix('#').unwrap_or(term);
    if digits(number) {
        return Some((strip(number), None, None));
    }
    if let Some((repo, n)) = term.split_once('#')
        && digits(n)
        && repo.matches('/').count() == 1
        && !repo.starts_with('/')
        && !repo.ends_with('/')
    {
        return Some((strip(n), Some(repo.to_string()), None));
    }
    let rest = term.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/')?;
    let parts: Vec<_> = path.trim_end_matches('/').split('/').collect();
    if parts.len() == 4 && matches!(parts[2], "pull" | "issues") && digits(parts[3]) {
        return Some((
            strip(parts[3]),
            Some(format!("{}/{}", parts[0], parts[1])),
            Some(host.to_string()),
        ));
    }
    None
}

fn match_reference(references: &[Reference], term: &str) -> Option<TermMatch> {
    let parsed = parse_reference_term(term);
    let mut best: Option<TermMatch> = None;
    for r in references {
        let score = if let Some((identifier, repository, host)) = &parsed {
            if r.identifier != *identifier
                || repository
                    .as_ref()
                    .is_some_and(|repo| r.container.to_lowercase() != *repo)
                || host.as_ref().is_some_and(|h| {
                    repository_key(r) != format!("{h}/{}", repository.as_deref().unwrap_or(""))
                })
            {
                continue;
            }
            (if repository.is_some() { 110. } else { 100. })
                + if r.relationship == Relationship::Created {
                    5.
                } else {
                    0.
                }
        } else {
            let mut words = vec![r.provider.as_str()];
            match r.kind.as_str() {
                "pull_request" => words.extend(["pr", "prs", "pull_request"]),
                "issue" => words.push("issue"),
                _ => {}
            }
            if r.relationship == Relationship::Created {
                words.push("created");
            }
            if term.chars().count() >= 2 && words.iter().any(|w| w.starts_with(term)) {
                40.
            } else if term.chars().count() >= 3 && r.container.to_lowercase().contains(term) {
                35.
            } else {
                continue;
            }
        };
        if best.as_ref().is_none_or(|b| score > b.score) {
            best = Some(TermMatch {
                score,
                indexes: Vec::new(),
                reference: Some(r.resource_key.clone()),
            });
        }
    }
    best
}

/// Every term must match the title, a status word or a reference. Best
/// first; weak hits far below the best are dropped.
/// `unseen` holds conversations with a result the user has not opened.
pub fn search(
    conversations: &[ConversationSummary],
    query: &str,
    unseen: &std::collections::HashSet<String>,
) -> Vec<Row> {
    let terms: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if terms.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<(f32, Row)> = Vec::new();
    for c in conversations {
        let title: Vec<char> = plain_title(&c.title)
            .chars()
            .map(|ch| ch.to_lowercase().next().unwrap_or(ch))
            .collect();
        let has_image = c.title.contains(IMAGE_MARKER);
        let words = status_words(c, Indicator::of(c).with_unseen(unseen.contains(&c.id)));
        let mut score = 0.;
        let mut indexes = Vec::new();
        let mut reference: Option<(f32, String)> = None;
        for term in &terms {
            let chars: Vec<char> = term.chars().collect();
            let mut candidates = vec![fuzzy(&title, &chars), match_reference(&c.references, term)];
            let word_hit = (has_image && (term == "image" || term == "screenshot"))
                || (chars.len() >= 2 && words.iter().any(|w| w.starts_with(term.as_str())));
            if word_hit {
                candidates.push(Some(TermMatch {
                    score: 60.,
                    indexes: Vec::new(),
                    reference: None,
                }));
            }
            let Some(best) = candidates
                .into_iter()
                .flatten()
                .max_by(|a, b| a.score.total_cmp(&b.score))
            else {
                score = 0.;
                break;
            };
            score += best.score;
            if let Some(key) = best.reference
                && reference.as_ref().is_none_or(|(s, _)| best.score > *s)
            {
                reference = Some((best.score, key));
            }
            indexes.extend(best.indexes);
        }
        if score > 0. {
            indexes.sort_unstable();
            indexes.dedup();
            hits.push((
                score,
                Row {
                    conversation: Rc::new(c.clone()),
                    highlight: indexes,
                    matched_reference: reference.map(|(_, k)| k),
                },
            ));
        }
    }
    hits.sort_by(|(sa, a), (sb, b)| {
        sb.total_cmp(sa)
            .then_with(|| by_last_prompt_desc(&a.conversation, &b.conversation))
    });
    let floor = hits.first().map_or(0., |(s, _)| s * 0.35);
    hits.into_iter()
        .filter(|(s, _)| *s >= floor)
        .map(|(_, row)| row)
        .collect()
}

// ---------- references ----------

/// Up to two tags: the matched one, then the first created and the first
/// referenced, then whatever comes next. Returns (shown, how many more).
pub fn reference_slots<'a>(
    references: &'a [Reference],
    matched: Option<&str>,
) -> (Vec<&'a Reference>, usize) {
    let mut shown: Vec<&Reference> = references
        .iter()
        .filter(|r| Some(r.resource_key.as_str()) == matched)
        .take(1)
        .collect();
    for relationship in [Relationship::Created, Relationship::Referenced] {
        if shown.iter().any(|r| r.relationship == relationship) {
            continue;
        }
        if let Some(r) = references.iter().find(|r| r.relationship == relationship) {
            shown.push(r);
        }
    }
    for r in references {
        if shown.len() >= 2 {
            break;
        }
        if !shown.iter().any(|s| std::ptr::eq(*s, r)) {
            shown.push(r);
        }
    }
    shown.truncate(2);
    (shown, references.len().saturating_sub(2))
}

/// The conversations that created or mentioned the pull request `key`, with
/// that reference: creators first, then by the last prompt.
pub fn linked<'a>(
    conversations: &'a [ConversationSummary],
    key: &str,
) -> Vec<(&'a ConversationSummary, &'a Reference)> {
    let created = |r: &Reference| r.relationship == Relationship::Created;
    let mut linked: Vec<_> = conversations
        .iter()
        .filter_map(|c| {
            let mut matches = c.references.iter().filter(|r| r.resource_key == key);
            let first = matches.next()?;
            let reference = if created(first) {
                first
            } else {
                matches.find(|r| created(r)).unwrap_or(first)
            };
            Some((c, reference))
        })
        .collect();
    linked.sort_by(|(a, a_ref), (b, b_ref)| {
        created(b_ref)
            .cmp(&created(a_ref))
            .then_with(|| by_last_prompt_desc(a, b))
    });
    linked
}

/// Short names for the repositories `references` point at, keyed by
/// [`repository_key`]: the repository name, or `owner/name` when two
/// owners share a name.
pub fn repository_labels<'a>(
    references: impl IntoIterator<Item = &'a Reference>,
) -> HashMap<String, String> {
    let mut containers: HashMap<String, String> = HashMap::new();
    for r in references {
        containers
            .entry(repository_key(r).to_lowercase())
            .or_insert_with(|| r.container.clone());
    }
    let name = |c: &str| c.rsplit('/').next().unwrap_or(c).to_string();
    let mut uses: HashMap<String, usize> = HashMap::new();
    for container in containers.values() {
        *uses.entry(name(container).to_lowercase()).or_default() += 1;
    }
    containers
        .into_iter()
        .map(|(key, container)| {
            let short = name(&container);
            let label = if uses[&short.to_lowercase()] > 1 {
                container
            } else {
                short
            };
            (key, label)
        })
        .collect()
}

/// `#12` in the project's own repository (`current`, as
/// [`github_repository`] returns it), otherwise `repo#12`.
pub fn reference_label(
    r: &Reference,
    labels: &HashMap<String, String>,
    current: Option<&str>,
) -> String {
    let key = repository_key(r).to_lowercase();
    if current == Some(key.as_str()) {
        return format!("#{}", r.identifier);
    }
    let label = labels.get(&key).cloned().unwrap_or_else(|| {
        r.container
            .rsplit('/')
            .next()
            .unwrap_or(&r.container)
            .to_string()
    });
    format!("{label}#{}", r.identifier)
}

/// `host/owner/repo` (lowercase) for a GitHub remote URL: https, ssh or
/// `git@host:owner/repo`, with or without `.git`.
pub fn remote_repository_key(url: &str) -> Option<String> {
    let url = url.trim();
    let rest = if let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .or_else(|| url.strip_prefix("ssh://"))
        .or_else(|| url.strip_prefix("git://"))
    {
        let rest = rest.rsplit_once('@').map_or(rest, |(_, r)| r);
        let (host, path) = rest.split_once('/')?;
        // Drop a port.
        format!("{}/{path}", host.split(':').next()?)
    } else {
        let (user_host, path) = url.split_once(':')?;
        let host = user_host.rsplit_once('@').map_or(user_host, |(_, h)| h);
        format!("{host}/{path}")
    };
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let parts: Vec<&str> = rest.split('/').collect();
    (parts.len() == 3 && parts.iter().all(|p| !p.is_empty())).then(|| rest.to_lowercase())
}

/// The `origin` remote of the repository at `directory` as
/// `host/owner/repo`, read from `.git/config` (following a worktree's
/// `.git` file to the shared config).
pub fn github_repository(directory: &str) -> Option<String> {
    let dot_git = std::path::Path::new(directory).join(".git");
    let git_dir = if dot_git.is_file() {
        let text = std::fs::read_to_string(&dot_git).ok()?;
        let target = text.trim().strip_prefix("gitdir:")?.trim();
        let dir = std::path::Path::new(directory).join(target);
        match std::fs::read_to_string(dir.join("commondir")) {
            Ok(common) => dir.join(common.trim()),
            Err(_) => dir,
        }
    } else {
        dot_git
    };
    let config = std::fs::read_to_string(git_dir.join("config")).ok()?;
    origin_url(&config).and_then(|url| remote_repository_key(&url))
}

/// `url` of `[remote "origin"]` in a git config.
fn origin_url(config: &str) -> Option<String> {
    let mut in_origin = false;
    for line in config.lines().map(str::trim) {
        if line.starts_with('[') {
            in_origin = line.replace(' ', "") == "[remote\"origin\"]";
        } else if in_origin
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == "url"
        {
            return Some(value.trim().to_string());
        }
    }
    None
}

/// How the Clean up dialog picks conversations to delete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prune {
    /// Not updated within this many days.
    OlderThanDays(i64),
    /// All but the most recently updated.
    KeepLatest(usize),
    /// Marked done.
    Completed,
}

/// The conversations [`Prune`] would delete (the web app's
/// `pruneProjectConversationsAndRefresh`); busy ones are skipped later.
pub fn prune_candidates(conversations: &[ConversationSummary], prune: Prune) -> Vec<String> {
    let mut ordered: Vec<&ConversationSummary> = conversations.iter().collect();
    ordered.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    match prune {
        Prune::KeepLatest(keep) => ordered
            .into_iter()
            .skip(keep)
            .map(|c| c.id.clone())
            .collect(),
        Prune::Completed => ordered
            .into_iter()
            .filter(|c| c.completed_at.is_some())
            .map(|c| c.id.clone())
            .collect(),
        Prune::OlderThanDays(days) => {
            let cutoff = chrono::Utc::now() - chrono::Duration::days(days);
            ordered
                .into_iter()
                .filter(|c| DateTime::parse_from_rfc3339(&c.updated_at).is_ok_and(|t| t < cutoff))
                .map(|c| c.id.clone())
                .collect()
        }
    }
}

/// "Created pull request owner/repo#12".
pub fn reference_description(r: &Reference) -> String {
    let kind = match r.kind.as_str() {
        "pull_request" => "pull request",
        "issue" => "issue",
        _ => "reference",
    };
    let verb = if r.relationship == Relationship::Created {
        "Created"
    } else {
        "Referenced"
    };
    format!("{verb} {kind} {}#{}", r.container, r.identifier)
}

/// The https URL of a GitHub reference, if it has a safe one.
pub fn reference_url(r: &Reference) -> Option<&str> {
    let url = r.url.as_deref()?;
    let rest = url.strip_prefix("https://")?;
    let host = rest.split('/').next().unwrap_or("");
    (r.provider == "github" && !host.contains('@')).then_some(url)
}

/// "now", "5m", "3h", "2d", "3w", "4mo", "2y".
pub fn relative_time(timestamp: &str) -> String {
    let Ok(time) = DateTime::parse_from_rfc3339(timestamp) else {
        return String::new();
    };
    let secs = chrono::Utc::now()
        .signed_duration_since(time)
        .num_seconds()
        .max(0);
    let (min, hr, day) = (secs / 60, secs / 3600, secs / 86_400);
    match () {
        _ if secs < 60 => "now".into(),
        _ if min < 60 => format!("{min}m"),
        _ if hr < 24 => format!("{hr}h"),
        _ if day < 7 => format!("{day}d"),
        _ if day / 7 < 5 => format!("{}w", day / 7),
        _ if day / 30 < 12 => format!("{}mo", day / 30),
        _ => format!("{}y", day / 30 / 12),
    }
}

/// "Dec 6, 2026, 12:29 AM", for the tooltip.
pub fn exact_time(timestamp: &str) -> String {
    DateTime::parse_from_rfc3339(timestamp)
        .map(|t| {
            t.with_timezone(&Local)
                .format("%b %-d, %Y, %-I:%M %p")
                .to_string()
        })
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "tests/conversation_list.rs"]
mod tests;
