//! The Git Changes panel's decisions, without GPUI: which files fall in
//! Staged and Unstaged, how they lay out as a tree or a flat list, what an
//! action on a selection covers, what a drop does, which menu items apply and
//! what the discard confirmation says. Ports of the web's
//! `git-panel-controller.ts`, `git-change-format.ts` and
//! `git-change-tree-expansion.ts`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use nerve_ui::components::tree::NodeSpec;
use nerve_ui::theme::Tone;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Area {
    Staged,
    Unstaged,
}

impl Area {
    pub const ALL: [Area; 2] = [Area::Staged, Area::Unstaged];

    pub fn id(self) -> &'static str {
        match self {
            Area::Staged => "staged",
            Area::Unstaged => "unstaged",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Area::Staged => "Staged",
            Area::Unstaged => "Unstaged",
        }
    }

    /// What dragging out of this area into the other one does.
    pub fn other(self) -> Area {
        match self {
            Area::Staged => Area::Unstaged,
            Area::Unstaged => Area::Staged,
        }
    }
}

/// A row of the tree. Paths in keys are relative to the repository, so a
/// repository nested in the project lays out from its own root.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum GitKey {
    /// A repository's header row; only with several repositories.
    Repo(String),
    Section(String, Area),
    Folder(String, Area, String),
    File(String, Area, String),
}

impl GitKey {
    pub fn repo(&self) -> &str {
        match self {
            GitKey::Repo(r)
            | GitKey::Section(r, _)
            | GitKey::Folder(r, ..)
            | GitKey::File(r, ..) => r,
        }
    }

    pub fn area(&self) -> Option<Area> {
        match self {
            GitKey::Repo(_) => None,
            GitKey::Section(_, a) | GitKey::Folder(_, a, _) | GitKey::File(_, a, _) => Some(*a),
        }
    }

    /// The id this row's expansion is stored under, within its repository:
    /// the web's `area:path` for folders (`area:` for a section).
    pub fn collapse_id(&self) -> String {
        match self {
            GitKey::Repo(_) => "@repo".to_string(),
            GitKey::Section(_, a) => format!("{}:", a.id()),
            GitKey::Folder(_, a, p) => format!("{}:{p}", a.id()),
            GitKey::File(_, a, p) => format!("{}:{p}", a.id()),
        }
    }
}

/// One changed file, as `git.project.files.status.get` reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// The repository's path in the project (`.` for a root repository).
    pub repo: String,
    /// Relative to the project root.
    pub path: String,
    pub renamed_from: Option<String>,
    pub index: char,
    pub worktree: char,
    pub staged: bool,
    pub untracked: bool,
}

impl Change {
    /// The path relative to its repository, which the file operations take.
    pub fn repo_path(&self) -> &str {
        repo_relative(&self.repo, &self.path)
    }

    /// A gitignored path (`!`). The project status feed lists these for the
    /// Files panel's decorations; they are not changes.
    pub fn is_ignored(&self) -> bool {
        self.index == '!' || self.worktree == '!'
    }

    pub fn in_area(&self, area: Area) -> bool {
        match area {
            Area::Staged => self.staged,
            Area::Unstaged => self.untracked || self.worktree != ' ',
        }
    }

    pub fn deleted(&self) -> bool {
        self.index == 'D' || self.worktree == 'D'
    }

    pub fn key(&self, area: Area) -> GitKey {
        GitKey::File(self.repo.clone(), area, self.repo_path().to_string())
    }
}

pub fn repo_relative<'a>(repo: &str, path: &'a str) -> &'a str {
    if repo == "." || repo.is_empty() {
        return path;
    }
    path.strip_prefix(repo)
        .and_then(|rest| rest.strip_prefix('/'))
        .unwrap_or(path)
}

/// A repository-relative path as a project-relative one.
pub fn project_path(repo: &str, rel: &str) -> String {
    match (repo, rel) {
        (".", rel) | ("", rel) => rel.to_string(),
        (repo, "") => repo.to_string(),
        (repo, rel) => format!("{repo}/{rel}"),
    }
}

// ---------- status glyphs ----------

/// The row tone, as the web's `fileStatusTone` (matching the Files panel).
pub fn status_tone(change: &Change) -> Tone {
    if change.deleted() {
        Tone::Destructive
    } else if change.untracked || change.index == 'A' {
        Tone::Success
    } else if change.index == 'R' || change.worktree == 'R' {
        Tone::Info
    } else {
        Tone::Warning
    }
}

pub fn status_letter(change: &Change, area: Area) -> char {
    if change.untracked {
        return '?';
    }
    let code = match area {
        Area::Staged => change.index,
        Area::Unstaged => change.worktree,
    };
    match code {
        ' ' if change.index != ' ' => change.index,
        ' ' => 'M',
        code => code,
    }
}

pub fn status_label(change: &Change, area: Area) -> &'static str {
    if change.untracked {
        return "untracked";
    }
    let code = match area {
        Area::Staged => change.index,
        Area::Unstaged => change.worktree,
    };
    match code {
        'A' => "added",
        'D' => "deleted",
        'R' => "renamed",
        'M' => "modified",
        'U' => "conflict",
        _ => area.id(),
    }
}

/// The tooltip of a file row.
pub fn status_title(change: &Change, area: Area) -> String {
    let from = change
        .renamed_from
        .as_deref()
        .map(|f| format!("{f} → "))
        .unwrap_or_default();
    format!("{} · {from}{}", status_label(change, area), change.path)
}

// ---------- layout ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewMode {
    Tree,
    Flat,
}

impl ViewMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ViewMode::Tree => "tree",
            ViewMode::Flat => "flat",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "tree" => Some(ViewMode::Tree),
            "flat" => Some(ViewMode::Flat),
            _ => None,
        }
    }

    pub fn toggled(self) -> Self {
        match self {
            ViewMode::Tree => ViewMode::Flat,
            ViewMode::Flat => ViewMode::Tree,
        }
    }
}

/// The children of one parent, to hand to `TreeModel::set_children`.
pub struct Level {
    pub parent: Option<GitKey>,
    pub children: Vec<NodeSpec<GitKey>>,
}

/// The whole tree: levels with parents before their children, and every row
/// that can expand.
pub struct Layout {
    pub levels: Vec<Level>,
    pub branches: Vec<GitKey>,
}

/// Lays out `changes`. A single repository shows its two sections at the
/// root, always; with several, each repository is a header, and one without
/// changes has no sections.
pub fn layout(repos: &[String], changes: &[Change], mode: ViewMode) -> Layout {
    let multi = repos.len() > 1;
    let mut out = Layout {
        levels: Vec::new(),
        branches: Vec::new(),
    };
    let mut roots = Vec::new();
    let mut sections = Vec::new();
    for repo in repos {
        let mine: Vec<&Change> = changes.iter().filter(|c| &c.repo == repo).collect();
        if multi {
            let key = GitKey::Repo(repo.clone());
            roots.push(NodeSpec::branch(key.clone(), repo_label(repo)));
            out.branches.push(key.clone());
            let children = if mine.is_empty() {
                Vec::new()
            } else {
                Area::ALL
                    .map(|a| NodeSpec::section(GitKey::Section(repo.clone(), a), a.title()))
                    .to_vec()
            };
            if !mine.is_empty() {
                sections.push((Some(key.clone()), repo.clone(), mine));
            }
            out.levels.push(Level {
                parent: Some(key),
                children,
            });
        } else {
            sections.push((None, repo.clone(), mine));
        }
    }
    if multi {
        out.levels.insert(
            0,
            Level {
                parent: None,
                children: roots,
            },
        );
    } else if let Some((_, repo, _)) = sections.first() {
        out.levels.push(Level {
            parent: None,
            children: Area::ALL
                .map(|a| NodeSpec::section(GitKey::Section(repo.clone(), a), a.title()))
                .to_vec(),
        });
    }
    for (_, repo, mine) in &sections {
        for area in Area::ALL {
            let section = GitKey::Section(repo.clone(), area);
            out.branches.push(section.clone());
            let files: Vec<&Change> = mine.iter().copied().filter(|c| c.in_area(area)).collect();
            match mode {
                ViewMode::Flat => out.levels.push(Level {
                    parent: Some(section),
                    children: flat_children(area, &files),
                }),
                ViewMode::Tree => tree_levels(repo, area, section, &files, &mut out),
            }
        }
    }
    out
}

/// The row text for a repository: its path, `project root` for `.`.
pub fn repo_label(repo: &str) -> String {
    if repo == "." {
        "project root".to_string()
    } else {
        repo.to_string()
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn flat_children(area: Area, files: &[&Change]) -> Vec<NodeSpec<GitKey>> {
    let mut files = files.to_vec();
    files.sort_by_cached_key(|c| c.repo_path().to_lowercase());
    files
        .into_iter()
        .map(|c| NodeSpec::leaf(c.key(area), file_name(c.repo_path())))
        .collect()
}

/// A folder under construction.
#[derive(Default)]
struct Dir {
    dirs: Vec<(String, Dir)>,
    files: Vec<(String, GitKey)>,
}

fn tree_levels(repo: &str, area: Area, section: GitKey, files: &[&Change], out: &mut Layout) {
    let mut root = Dir::default();
    for change in files {
        let rel = change.repo_path();
        let mut node = &mut root;
        let mut segments = rel.split('/').peekable();
        while let Some(segment) = segments.next() {
            if segments.peek().is_none() {
                node.files.push((segment.to_string(), change.key(area)));
            } else {
                let at = match node.dirs.iter().position(|(n, _)| n == segment) {
                    Some(at) => at,
                    None => {
                        node.dirs.push((segment.to_string(), Dir::default()));
                        node.dirs.len() - 1
                    }
                };
                node = &mut node.dirs[at].1;
            }
        }
    }
    emit_dir(repo, area, section, "", root, out);
}

fn emit_dir(repo: &str, area: Area, parent: GitKey, prefix: &str, dir: Dir, out: &mut Layout) {
    let mut dirs = dir.dirs;
    let mut files = dir.files;
    dirs.sort_by_cached_key(|(n, _)| n.to_lowercase());
    files.sort_by_cached_key(|(n, _)| n.to_lowercase());
    let mut children = Vec::with_capacity(dirs.len() + files.len());
    let mut subtrees = Vec::new();
    for (name, sub) in dirs {
        let path = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}/{name}")
        };
        let key = GitKey::Folder(repo.to_string(), area, path.clone());
        children.push(NodeSpec::branch(key.clone(), Arc::<str>::from(name)));
        out.branches.push(key.clone());
        subtrees.push((key, path, sub));
    }
    for (name, key) in files {
        children.push(NodeSpec::leaf(key, Arc::<str>::from(name)));
    }
    out.levels.push(Level {
        parent: Some(parent),
        children,
    });
    for (key, path, sub) in subtrees {
        emit_dir(repo, area, key, &path, sub, out);
    }
}

/// How many changed files each section and folder holds.
pub fn counts(changes: &[Change]) -> HashMap<GitKey, usize> {
    let mut counts = HashMap::new();
    for change in changes {
        for area in Area::ALL.into_iter().filter(|a| change.in_area(*a)) {
            let rel = change.repo_path();
            *counts
                .entry(GitKey::Section(change.repo.clone(), area))
                .or_insert(0) += 1;
            let mut end = 0;
            while let Some(slash) = rel[end..].find('/') {
                end += slash;
                *counts
                    .entry(GitKey::Folder(
                        change.repo.clone(),
                        area,
                        rel[..end].to_string(),
                    ))
                    .or_insert(0) += 1;
                end += 1;
            }
        }
    }
    counts
}

// ---------- expansion ----------

/// The rows to show expanded: every one the user has not collapsed.
pub fn expanded_keys(
    branches: &[GitKey],
    collapsed: &HashMap<String, HashSet<String>>,
) -> Vec<GitKey> {
    branches
        .iter()
        .filter(|k| {
            !collapsed
                .get(k.repo())
                .is_some_and(|set| set.contains(&k.collapse_id()))
        })
        .cloned()
        .collect()
}

/// The most collapsed folders kept per repository, as the web does.
pub const MAX_COLLAPSED: usize = 2_000;

/// Records the expansion the tree shows: collapsed rows join the set and
/// expanded ones leave it. Rows not in `branches` keep what they had.
/// Returns the repositories whose set changed.
pub fn sync_collapsed(
    collapsed: &mut HashMap<String, HashSet<String>>,
    branches: &[GitKey],
    is_expanded: impl Fn(&GitKey) -> bool,
) -> Vec<String> {
    let mut changed = Vec::new();
    for key in branches {
        let set = collapsed.entry(key.repo().to_string()).or_default();
        let id = key.collapse_id();
        let touched = if is_expanded(key) {
            set.remove(&id)
        } else if set.len() < MAX_COLLAPSED {
            set.insert(id)
        } else {
            false
        };
        if touched && !changed.iter().any(|r| r == key.repo()) {
            changed.push(key.repo().to_string());
        }
    }
    changed
}

// ---------- actions ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Stage,
    Unstage,
    Discard,
}

impl Op {
    pub fn label(self) -> &'static str {
        match self {
            Op::Stage => "Stage",
            Op::Unstage => "Unstage",
            Op::Discard => "Discard",
        }
    }
}

/// A file an action on some rows covers, in one section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub area: Area,
    pub repo: String,
    /// Relative to the repository.
    pub path: String,
    pub deleted: bool,
}

/// What a request carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub repo: String,
    pub path: String,
}

/// The files `keys` cover, each in the section it was picked from, in the
/// order of `changes`.
pub fn resolve(keys: &[GitKey], changes: &[Change]) -> Vec<Entry> {
    let mut files: HashSet<&GitKey> = HashSet::new();
    let mut folders: Vec<(&str, Area, &str)> = Vec::new();
    let mut sections: HashSet<(&str, Area)> = HashSet::new();
    let mut repos: HashSet<&str> = HashSet::new();
    for key in keys {
        match key {
            GitKey::File(..) => {
                files.insert(key);
            }
            GitKey::Folder(r, a, p) => folders.push((r, *a, p)),
            GitKey::Section(r, a) => {
                sections.insert((r, *a));
            }
            GitKey::Repo(r) => {
                repos.insert(r);
            }
        }
    }
    let mut entries = Vec::new();
    for change in changes {
        let rel = change.repo_path();
        for area in Area::ALL.into_iter().filter(|a| change.in_area(*a)) {
            let covered = repos.contains(change.repo.as_str())
                || sections.contains(&(change.repo.as_str(), area))
                || files.contains(&change.key(area))
                || folders.iter().any(|(r, a, p)| {
                    *r == change.repo
                        && *a == area
                        && rel
                            .strip_prefix(p)
                            .is_some_and(|rest| rest.starts_with('/'))
                });
            if covered {
                entries.push(Entry {
                    area,
                    repo: change.repo.clone(),
                    path: rel.to_string(),
                    deleted: change.deleted(),
                });
            }
        }
    }
    entries
}

/// The requests for `op` over `entries`: staging takes the unstaged ones,
/// unstaging the staged ones, and a file asked for twice is sent once.
pub fn plan(op: Op, entries: &[Entry]) -> Vec<Target> {
    let mut seen = HashSet::new();
    entries
        .iter()
        .filter(|e| match op {
            Op::Stage => e.area == Area::Unstaged,
            Op::Unstage => e.area == Area::Staged,
            Op::Discard => true,
        })
        .filter(|e| seen.insert((e.repo.as_str(), e.path.as_str())))
        .map(|e| Target {
            repo: e.repo.clone(),
            path: e.path.clone(),
        })
        .collect()
}

/// What dropping `dragged` on `target` does: dropping on a section (or in
/// it) moves files from the other section of the same repository there.
pub fn drop_op(target: &GitKey, dragged: &[GitKey]) -> Option<Op> {
    let area = target.area()?;
    let any = dragged
        .iter()
        .any(|k| k.repo() == target.repo() && k.area() == Some(area.other()));
    any.then_some(match area {
        Area::Staged => Op::Stage,
        Area::Unstaged => Op::Unstage,
    })
}

// ---------- discard confirmation ----------

fn plural(count: usize, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

/// The confirmation's title and text for discarding `count` files picked
/// through `keys`.
pub fn discard_message(keys: &[GitKey], count: usize) -> (String, String) {
    let title = if count == 1 {
        "Discard change?"
    } else {
        "Discard changes?"
    };
    let text = match keys {
        [GitKey::File(_, _, path)] => {
            format!("This will permanently discard all uncommitted changes for {path}.")
        }
        [GitKey::Folder(_, _, path)] => format!(
            "This will permanently discard {} in {path}.",
            plural(count, "changed file")
        ),
        [GitKey::Section(_, area)] => format!(
            "This will permanently discard all {} {} {}.",
            count,
            area.id(),
            if count == 1 { "change" } else { "changes" }
        ),
        _ => format!(
            "This will permanently discard uncommitted changes in {}.",
            plural(count, "file")
        ),
    };
    (title.to_string(), text)
}

// ---------- menus ----------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKind {
    OpenDiff,
    OpenFile,
    Stage,
    Unstage,
    Discard,
    Stash,
    Mention,
    CopyPath,
    CopyRelativePath,
    OpenWithDefault,
    ShowInFileManager,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuItem {
    Action { kind: MenuKind, label: String },
    Separator,
}

/// A row's path in the project, and whether it is a folder; none for
/// sections and the project's own repository.
pub fn key_path(key: &GitKey) -> Option<(String, bool)> {
    match key {
        GitKey::File(r, _, p) => Some((project_path(r, p), false)),
        GitKey::Folder(r, _, p) => Some((project_path(r, p), true)),
        GitKey::Repo(r) if r != "." => Some((r.clone(), true)),
        _ => None,
    }
}

/// The distinct project paths of `keys`, in order.
pub fn key_paths(keys: &[GitKey]) -> Vec<(String, bool)> {
    let mut seen = HashSet::new();
    keys.iter()
        .filter_map(key_path)
        .filter(|(p, _)| seen.insert(p.clone()))
        .collect()
}

/// The context menu for `keys` (the selection, or the row under the
/// pointer).
pub fn menu_items(keys: &[GitKey], entries: &[Entry]) -> Vec<MenuItem> {
    let all = keys
        .iter()
        .all(|k| matches!(k, GitKey::Section(..) | GitKey::Repo(_)));
    let suffix = if all { " all" } else { "" };
    let action = |kind, verb: &str| MenuItem::Action {
        kind,
        label: format!("{verb}{suffix}"),
    };
    let mut items = Vec::new();
    // One file row: its diff, and the file itself unless it was deleted.
    if let [GitKey::File(..)] = keys {
        items.push(MenuItem::Action {
            kind: MenuKind::OpenDiff,
            label: "Open diff".to_string(),
        });
        if entries.iter().any(|e| !e.deleted) {
            items.push(MenuItem::Action {
                kind: MenuKind::OpenFile,
                label: "Open file".to_string(),
            });
        }
        items.push(MenuItem::Separator);
    }
    if !plan(Op::Stage, entries).is_empty() {
        items.push(action(MenuKind::Stage, "Stage"));
    }
    if !plan(Op::Unstage, entries).is_empty() {
        items.push(action(MenuKind::Unstage, "Unstage"));
    }
    if !entries.is_empty() {
        items.push(action(MenuKind::Discard, "Discard"));
    }
    // Stashing takes one row's changes: a section, a folder or a file.
    if let [key] = keys
        && key.area().is_some()
        && !entries.is_empty()
    {
        items.push(action(MenuKind::Stash, "Stash"));
    }
    let paths = key_paths(keys);
    let group = |items: &mut Vec<MenuItem>, more: Vec<MenuItem>| {
        if !more.is_empty() {
            if !items.is_empty() {
                items.push(MenuItem::Separator);
            }
            items.extend(more);
        }
    };
    let plain = |kind, label: &str| MenuItem::Action {
        kind,
        label: label.to_string(),
    };
    if !paths.is_empty() {
        group(
            &mut items,
            vec![plain(MenuKind::Mention, "Mention in conversation")],
        );
        group(
            &mut items,
            vec![
                plain(MenuKind::CopyPath, "Copy path"),
                plain(MenuKind::CopyRelativePath, "Copy relative path"),
            ],
        );
    }
    if paths.len() == 1 {
        let present = entries.iter().any(|e| !e.deleted);
        let folder = paths[0].1;
        let mut more = Vec::new();
        if present || folder {
            more.push(plain(MenuKind::OpenWithDefault, "Open in default app"));
        }
        more.push(plain(MenuKind::ShowInFileManager, "Show in file manager"));
        group(&mut items, more);
    }
    items
}

/// The text Copy path puts on the clipboard: one path per line, absolute
/// under `directory` or relative to it.
pub fn copy_text(paths: &[String], directory: &str, relative: bool) -> String {
    paths
        .iter()
        .map(|p| {
            if relative {
                p.clone()
            } else {
                format!("{}/{p}", directory.trim_end_matches('/'))
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The Changes section's count text, from the same file list as the tree
/// (the web's `GitPanel` changes meta). `None` while that list has not
/// loaded: the repository summary's count may disagree with it, so it is
/// never shown in its place.
pub fn changes_meta(loaded: bool, files: usize, staged: usize) -> Option<String> {
    loaded.then(|| match (files, staged) {
        (0, _) => "none".to_string(),
        (n, 0) => n.to_string(),
        (n, s) => format!("{n} \u{b7} {s} staged"),
    })
}

/// The daemon replaced this read with a newer one (`Git refresh superseded`,
/// reported as an `InternalError` with no dedicated code). Not a failure.
pub fn is_superseded(error: &nerve_client::ClientError) -> bool {
    matches!(error, nerve_client::ClientError::Protocol { message, .. }
        if message.contains("Git refresh superseded"))
}

/// The empty state: the project has no repository only when the daemon
/// finished discovery and says so (not while loading, not after read errors).
pub fn not_a_repository(loaded: bool, project_is_repo: bool, repos: usize) -> bool {
    loaded && !project_is_repo && repos == 0
}

/// The label of an empty placeholder under `parent`.
pub fn empty_label(parent: Option<&GitKey>) -> &'static str {
    match parent {
        Some(GitKey::Section(_, Area::Staged)) => "No staged changes",
        _ => "Working tree clean",
    }
}

#[cfg(test)]
#[path = "tests/model.rs"]
mod tests;
