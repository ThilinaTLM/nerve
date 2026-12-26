//! The changed files as a folder tree, on the shared [`TreeView`]: chains of
//! single folders are one row, and everything starts open.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement, IntoElement,
    ParentElement, StatefulInteractiveElement, Styled, div, rems,
};
use nerve_client::contracts::{GithubPrFile, GithubPrFileStatus};
use nerve_ui::components::tree::{NodeSpec, TreeRow, TreeView};
use nerve_ui::components::{DiffStat, PANEL_BODY_BOTTOM_PADDING};
use nerve_ui::prelude::*;
use nerve_ui::{FileIcon, IconSize};

use super::PullRequestPane;
use crate::github::detail::{file_status_letter, file_status_title};

/// A node by its path in the repository.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum FileKey {
    Folder(String),
    File(String),
}

/// The files by path, for drawing their rows.
pub(super) type FileRows = Rc<RefCell<HashMap<String, GithubPrFile>>>;

/// The children of one folder (the roots for `None`).
type Level = (Option<FileKey>, Vec<NodeSpec<FileKey>>);

#[derive(Default)]
struct Dir<'a> {
    dirs: BTreeMap<&'a str, Dir<'a>>,
    files: Vec<&'a str>,
}

/// The tree's levels, parents first, folders before files; and the file on
/// its first row.
fn levels<'a>(paths: impl IntoIterator<Item = &'a str>) -> (Vec<Level>, Option<String>) {
    let mut root = Dir::default();
    for path in paths {
        let mut dir = &mut root;
        let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
        for name in folder.split('/').filter(|name| !name.is_empty()) {
            dir = dir.dirs.entry(name).or_default();
        }
        dir.files.push(path);
    }
    let (mut out, mut first) = (Vec::new(), None);
    push_level(None, "", root, &mut out, &mut first);
    (out, first)
}

fn push_level(
    parent: Option<FileKey>,
    prefix: &str,
    mut dir: Dir,
    out: &mut Vec<Level>,
    first: &mut Option<String>,
) {
    let mut dirs: Vec<(&str, Dir)> = dir.dirs.into_iter().collect();
    dirs.sort_by_cached_key(|(name, _)| name.to_lowercase());
    dir.files.sort_by_cached_key(|path| path.to_lowercase());
    let folder = |name: &str| format!("{prefix}{name}");
    let children = dirs
        .iter()
        .map(|(name, _)| NodeSpec::branch(FileKey::Folder(folder(name)), *name))
        .chain(dir.files.iter().map(|path| {
            let name = path.rsplit('/').next().unwrap_or(path);
            NodeSpec::leaf(FileKey::File(path.to_string()), name)
        }))
        .collect();
    out.push((parent, children));
    for (name, sub) in dirs {
        let path = folder(name);
        let prefix = format!("{path}/");
        push_level(Some(FileKey::Folder(path)), &prefix, sub, out, first);
    }
    if first.is_none() {
        *first = dir.files.first().map(|path| path.to_string());
    }
}

pub(super) fn view(rows: FileRows, cx: &mut Context<PullRequestPane>) -> Entity<TreeView<FileKey>> {
    cx.new(|cx| {
        let mut tree = TreeView::new(
            "pr-files-tree",
            move |row, _state, _window, cx| render_row(row, &rows, cx),
            cx,
        )
        // Folders show open and closed in their icon.
        .disclosure(false)
        .bottom_padding(PANEL_BODY_BOTTOM_PADDING);
        tree.update_model(cx, |model| model.set_fold_single_children(true));
        tree
    })
}

/// Shows `files`. Folders open when they first appear and then stay as the
/// user left them. Returns the file on the first row.
pub(super) fn show(
    tree: &Entity<TreeView<FileKey>>,
    rows: &FileRows,
    files: &[GithubPrFile],
    cx: &mut App,
) -> Option<String> {
    *rows.borrow_mut() = files
        .iter()
        .map(|file| (file.path.clone(), file.clone()))
        .collect();
    let (levels, first) = levels(files.iter().map(|file| file.path.as_str()));
    tree.update(cx, |tree, cx| {
        tree.update_model(cx, |model| {
            let mut open: Vec<FileKey> = model.expanded().cloned().collect();
            open.extend(
                levels
                    .iter()
                    .filter_map(|(parent, _)| parent.clone())
                    .filter(|key| !model.contains(key)),
            );
            for (parent, children) in levels {
                model.set_children(parent.as_ref(), children);
            }
            model.set_expanded(open);
        })
    });
    first
}

fn status_tone(status: GithubPrFileStatus) -> Tone {
    match status {
        GithubPrFileStatus::Added => Tone::Success,
        GithubPrFileStatus::Removed => Tone::Destructive,
        GithubPrFileStatus::Renamed | GithubPrFileStatus::Copied => Tone::Info,
        _ => Tone::Warning,
    }
}

fn render_row(row: &TreeRow<FileKey>, rows: &FileRows, cx: &mut App) -> AnyElement {
    let base = h_flex().w_full().min_w_0().gap_1p5();
    let path = match &row.key {
        Some(FileKey::File(path)) => path,
        Some(FileKey::Folder(_)) => {
            let mut parts: Vec<&str> = row.folded.iter().map(|s| &*s.label).collect();
            parts.push(&row.label);
            return base
                .child(FileIcon::new(&row.label, true, row.expanded).size(IconSize::Medium))
                .child(div().flex_1().min_w_0().truncate().child(parts.join(" / ")))
                .into_any_element();
        }
        None => return div().into_any_element(),
    };
    let rows = rows.borrow();
    let Some(file) = rows.get(path) else {
        return div().into_any_element();
    };
    let color = cx.theme().status(status_tone(file.status)).fg;
    base.child(FileIcon::new(&row.label, false, false).size(IconSize::Medium))
        .child(
            div()
                .id("name")
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(color)
                .tooltip(Tooltip::text(format!(
                    "{path}\n{}",
                    file_status_title(file.status)
                )))
                .child(row.label.to_string()),
        )
        .child(DiffStat::new(file.additions, file.deletions))
        .child(
            div()
                .flex_none()
                .w(rems(0.875))
                .text_center()
                .text_color(color)
                .child(file_status_letter(file.status)),
        )
        .into_any_element()
}

#[cfg(test)]
#[path = "tests/file_tree.rs"]
mod tests;
