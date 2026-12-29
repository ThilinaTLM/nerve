//! The Pull Requests panel's list rules: search, quick filters, the filter
//! menu, grouping by repository and the remembered preferences. A port of
//! the web's `pr-filters.ts` and `pr-panel-preferences.ts`.

use std::collections::{BTreeSet, HashMap, HashSet};

use nerve_client::contracts::{GithubPr, GithubPrSnapshot};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Drafts {
    #[default]
    Include,
    Exclude,
    Only,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sort {
    #[default]
    #[serde(rename = "updated-desc")]
    UpdatedDesc,
    #[serde(rename = "updated-asc")]
    UpdatedAsc,
}

/// The filter menu: drafts, labels and sort.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FilterConfig {
    pub drafts: Drafts,
    pub labels: Vec<String>,
    pub sort: Sort,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quick {
    #[default]
    All,
    Mine,
    Review,
}

/// Remembered per project: the quick filter and the filter menu.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub quick: Quick,
    pub filters: FilterConfig,
}

impl FilterConfig {
    /// Trimmed, de-duplicated labels (at most 20).
    pub fn normalized(&self) -> FilterConfig {
        let mut seen = HashSet::new();
        let labels = self
            .labels
            .iter()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty() && seen.insert(l.clone()))
            .take(20)
            .collect();
        FilterConfig {
            drafts: self.drafts,
            labels,
            sort: self.sort,
        }
    }

    /// How many menu settings differ from the defaults.
    pub fn active_count(&self) -> usize {
        let f = self.normalized();
        usize::from(f.drafts != Drafts::Include)
            + f.labels.len()
            + usize::from(f.sort != Sort::UpdatedDesc)
    }
}

/// Case-insensitive search over repository name, title, number (with or
/// without `#`, prefix match), author and head branch. Every word must match
/// some field; an empty query matches everything.
pub fn matches_search(query: &str, repository: &str, pr: &GithubPr) -> bool {
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() {
        return true;
    }
    let fields = [
        repository.to_lowercase(),
        pr.title.to_lowercase(),
        pr.author.clone().unwrap_or_default().to_lowercase(),
        pr.head_ref_name.to_lowercase(),
    ];
    let number = pr.number.to_string();
    words.iter().all(|word| {
        if fields.iter().any(|f| f.contains(word)) {
            return true;
        }
        let digits = word.strip_prefix('#').unwrap_or(word);
        digits.chars().all(|c| c.is_ascii_digit()) && number.starts_with(digits)
    })
}

/// One GitHub repository (`owner/name`) shown once in the list.
#[derive(Clone, Debug)]
pub struct Source<'a> {
    /// Lowercase `owner/name`.
    pub key: String,
    pub name: String,
    /// The primary checkout's path, which opens PRs.
    pub repository: String,
    pub prs: &'a [GithubPr],
    pub viewer: Option<String>,
    /// Head branches checked out in any local worktree of the repository.
    pub checked_out: &'a HashSet<String>,
    pub truncated: bool,
}

pub struct Group<'a> {
    pub key: String,
    pub name: String,
    pub repository: String,
    pub truncated: bool,
    /// Checked-out PRs first, then the configured order.
    pub prs: Vec<(&'a GithubPr, bool)>,
}

pub struct ListOptions<'a> {
    pub query: &'a str,
    pub quick: Quick,
    pub filters: &'a FilterConfig,
}

fn passes(pr: &GithubPr, source: &Source, options: &ListOptions) -> bool {
    let f = options.filters;
    let viewer = source.viewer.as_ref().map(|v| v.to_lowercase());
    pr.state == "OPEN"
        && match f.drafts {
            Drafts::Include => true,
            Drafts::Only => pr.is_draft,
            Drafts::Exclude => !pr.is_draft,
        }
        && f.labels
            .iter()
            .all(|l| pr.labels.iter().any(|c| c.eq_ignore_ascii_case(l)))
        && match options.quick {
            Quick::All => true,
            Quick::Mine => {
                viewer.is_some_and(|v| pr.author.as_ref().is_some_and(|a| a.to_lowercase() == v))
            }
            Quick::Review => pr.review_requested,
        }
        && matches_search(options.query, &source.name, pr)
}

/// Filters, searches and orders PRs per repository. Repositories sort by
/// name; repositories without matches are omitted.
pub fn group_by_repository<'a>(sources: &[Source<'a>], options: &ListOptions) -> Vec<Group<'a>> {
    let filters = options.filters.normalized();
    let options = ListOptions {
        query: options.query,
        quick: options.quick,
        filters: &filters,
    };
    let ascending = filters.sort == Sort::UpdatedAsc;
    let mut groups = Vec::new();
    for source in sources {
        let mut prs: Vec<(&GithubPr, bool)> = source
            .prs
            .iter()
            .filter(|pr| passes(pr, source, &options))
            .map(|pr| (pr, source.checked_out.contains(&pr.head_ref_name)))
            .collect();
        prs.sort_by(|(a, a_out), (b, b_out)| {
            b_out
                .cmp(a_out)
                .then_with(|| {
                    let order = a.updated_at.cmp(&b.updated_at);
                    if ascending { order } else { order.reverse() }
                })
                .then_with(|| b.number.cmp(&a.number))
        });
        if !prs.is_empty() {
            groups.push(Group {
                key: source.key.clone(),
                name: source.name.clone(),
                repository: source.repository.clone(),
                truncated: source.truncated,
                prs,
            });
        }
    }
    groups.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.key.cmp(&b.key))
    });
    groups
}

/// Distinct labels of the open PRs, sorted case-insensitively.
pub fn available_labels(sources: &[Source]) -> Vec<String> {
    let mut labels: HashMap<String, String> = HashMap::new();
    for source in sources {
        for pr in source.prs {
            for label in &pr.labels {
                labels
                    .entry(label.to_lowercase())
                    .or_insert_with(|| label.clone());
            }
        }
    }
    let mut labels: Vec<String> = labels.into_values().collect();
    labels.sort_by_key(|l| l.to_lowercase());
    labels
}

/// Matching PRs per quick filter with the filter menu applied, before search.
pub fn quick_counts(sources: &[Source], filters: &FilterConfig) -> [usize; 3] {
    [Quick::All, Quick::Mine, Quick::Review].map(|quick| {
        group_by_repository(
            sources,
            &ListOptions {
                query: "",
                quick,
                filters,
            },
        )
        .iter()
        .map(|g| g.prs.len())
        .sum()
    })
}

/// `owner/name` (lowercase key) and `name` of a GitHub repository URL.
pub fn repository_key(url: Option<&str>) -> Option<(String, String)> {
    let url = url?;
    let rest = url.split_once("://")?.1;
    let path = rest.split_once('/')?.1;
    let path = path.split(['?', '#']).next()?;
    let path = path.strip_suffix(".git").unwrap_or(path);
    let mut parts = path.split('/').filter(|p| !p.is_empty());
    let (owner, name) = (parts.next()?, parts.next()?);
    Some((format!("{owner}/{name}").to_lowercase(), name.to_string()))
}

/// The current pull request of the local branch `branch`; merged ones are
/// history. Every fork has the base branch too, so there only the viewer's own
/// fork counts. Elsewhere a fork's branch of that name was most likely checked
/// out to look at it, but one of the repository itself comes first.
pub fn branch_pr<'a>(
    snapshot: &'a GithubPrSnapshot,
    branch: &str,
    on_base_branch: bool,
) -> Option<&'a GithubPr> {
    let repository = repository_key(snapshot.repository_url.as_deref()).map(|(key, _)| key);
    let same =
        |a: Option<&str>, b: Option<&str>| a.zip(b).is_some_and(|(a, b)| a.eq_ignore_ascii_case(b));
    let own = |pr: &GithubPr| {
        same(pr.head_repository.as_deref(), repository.as_deref())
            || same(pr.author.as_deref(), snapshot.viewer.as_deref())
    };
    snapshot
        .prs
        .iter()
        .filter(|pr| pr.head_ref_name == branch && pr.state != "MERGED")
        .filter(|pr| !on_base_branch || own(pr))
        .max_by_key(|pr| (own(pr), pr.number))
}

/// One local checkout of a repository, as the git snapshot describes it.
#[derive(Clone, Debug)]
pub struct Checkout {
    pub relative_path: String,
    pub name: String,
    pub current_branch: Option<String>,
    /// Remote URL once the repository's PR snapshot resolved it.
    pub repository_url: Option<String>,
}

/// Checkouts of one GitHub remote (worktrees, separate clones).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckoutGroup {
    pub key: String,
    pub name: String,
    /// The primary checkout: shallowest path, then alphabetical.
    pub repository: String,
    pub checked_out: HashSet<String>,
}

/// Merges checkouts of one GitHub remote by `owner/name`; checkouts whose
/// remote is not resolved yet stay separate.
pub fn group_checkouts(checkouts: &[Checkout]) -> Vec<CheckoutGroup> {
    let depth = |path: &str| {
        if path == "." {
            0
        } else {
            path.split('/').count()
        }
    };
    let mut order: Vec<String> = Vec::new();
    let mut by_key: HashMap<String, (String, Vec<&Checkout>)> = HashMap::new();
    for checkout in checkouts {
        let parsed = repository_key(checkout.repository_url.as_deref());
        let (key, name) = match parsed {
            Some((key, name)) => (key, name),
            None => (
                format!("path:{}", checkout.relative_path),
                checkout.name.clone(),
            ),
        };
        if !by_key.contains_key(&key) {
            order.push(key.clone());
        }
        by_key
            .entry(key)
            .or_insert((name, Vec::new()))
            .1
            .push(checkout);
    }
    order
        .into_iter()
        .map(|key| {
            let (name, mut members) = by_key.remove(&key).expect("keyed above");
            members.sort_by(|a, b| {
                depth(&a.relative_path)
                    .cmp(&depth(&b.relative_path))
                    .then_with(|| a.relative_path.cmp(&b.relative_path))
            });
            let checked_out: BTreeSet<&String> = members
                .iter()
                .filter_map(|m| m.current_branch.as_ref())
                .collect();
            CheckoutGroup {
                key,
                name,
                repository: members[0].relative_path.clone(),
                checked_out: checked_out.into_iter().cloned().collect(),
            }
        })
        .collect()
}

#[cfg(test)]
#[path = "tests/filters.rs"]
mod tests;
