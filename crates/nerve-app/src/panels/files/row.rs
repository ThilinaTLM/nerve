//! One row of the file tree: Material icon, name, git badge or progress.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{AnyElement, App, Entity, EntityId, Window, div, rems};
use nerve_ui::components::tree::{RowKind, RowState, TreeRow};
use nerve_ui::prelude::*;
use nerve_ui::{FileIcon, Spinner};

use crate::files::git_status::Tone as GitTone;
use crate::files::{FilePath, FilesModel};

/// What the row closures read without access to the panel: rebuilt by the
/// panel whenever the files change.
#[derive(Default)]
pub struct Shared {
    /// Dimmed entries: ignored, cut, or being worked on.
    pub dim: HashSet<String>,
    /// Entries a file operation is working on.
    pub pending: HashSet<String>,
    /// Symlinked entries, and whether each is a folder.
    pub symlinks: HashMap<String, bool>,
    /// An entry near the end of a folder's loaded page → the folder.
    pub page_triggers: HashMap<String, String>,
    /// The names in the folder an inline edit is working in.
    pub siblings: HashSet<String>,
    /// The tree, to recognise its own drags.
    pub tree_id: Option<EntityId>,
}

pub type SharedRef = Rc<RefCell<Shared>>;

fn tone(git: GitTone) -> Tone {
    match git {
        GitTone::Neutral => Tone::Neutral,
        GitTone::Info => Tone::Info,
        GitTone::Success => Tone::Success,
        GitTone::Warning => Tone::Warning,
        GitTone::Destructive => Tone::Destructive,
    }
}

pub fn render_row(
    row: &TreeRow<FilePath>,
    state: RowState,
    files: &Entity<FilesModel>,
    shared: &SharedRef,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let Some(key) = &row.key else {
        // The inline row that names a new entry.
        let branch = matches!(row.kind, RowKind::Create { branch: true, .. });
        return h_flex()
            .w_full()
            .gap_1p5()
            .child(FileIcon::new("", branch, false).size(IconSize::Medium))
            .children(state.edit.as_ref().map(|e| e.element()))
            .into_any_element();
    };
    let path = key.as_str();
    let (symlink, pending, trigger) = {
        let shared = shared.borrow();
        (
            shared.symlinks.get(path).copied(),
            shared.pending.contains(path),
            shared.page_triggers.get(path).cloned(),
        )
    };
    // The next page of a folder loads as its last rows scroll into view.
    if let Some(directory) = trigger.filter(|_| !state.sticky) {
        let files = files.clone();
        window.defer(cx, move |_, cx| {
            files.update(cx, |files, cx| files.load_more(&directory, cx));
        });
    }
    // A folder's status covers what is below it, so the outermost folder of a
    // chain speaks for the row.
    let outermost = row.folded.first().map_or(path, |s| s.key.as_str());
    let decoration = files.read(cx).decorations().and_then(|d| d.get(outermost));
    let is_dir = row.is_branch() || symlink == Some(true);
    let name_color = decoration
        .as_ref()
        .filter(|d| d.tone != GitTone::Neutral)
        .map(|d| cx.theme().status(tone(d.tone)).fg);

    let name = match &state.edit {
        Some(edit) => edit.element(),
        None => {
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                // The row acts on the last folder of a chain: keep its name.
                .when(!row.folded.is_empty(), |el| el.text_ellipsis_start())
                .when_some(name_color, |el, color| el.text_color(color))
                .child(row.full_label())
                .into_any_element()
        }
    };

    let badge = if pending {
        Some(Spinner::new().size(IconSize::XSmall).into_any_element())
    } else {
        decoration.as_ref().and_then(|d| {
            if is_dir {
                (d.tone != GitTone::Neutral).then(|| {
                    div()
                        .size(rems(0.375))
                        .rounded_full()
                        .bg(cx.theme().status(tone(d.tone)).fg)
                        .into_any_element()
                })
            } else {
                (!d.label.is_empty()).then(|| {
                    Label::new(d.label)
                        .color(TextColor::Status(tone(d.tone)))
                        .into_any_element()
                })
            }
        })
    };

    h_flex()
        .w_full()
        .gap_1p5()
        .child(if state.loading {
            // Same box as the icon, so nothing shifts when the folder opens.
            Spinner::new().size(IconSize::Medium).into_any_element()
        } else {
            FileIcon::new(&row.label, is_dir, row.expanded)
                .size(IconSize::Medium)
                .into_any_element()
        })
        .when(symlink.is_some(), |el| {
            el.child(
                Icon::new(IconName::Link)
                    .size(IconSize::XSmall)
                    .color(TextColor::Muted),
            )
        })
        .child(name)
        .children(badge.map(|b| {
            div()
                .flex_none()
                .w(rems(0.75))
                .h_flex()
                .justify_center()
                .child(b)
        }))
        .into_any_element()
}
