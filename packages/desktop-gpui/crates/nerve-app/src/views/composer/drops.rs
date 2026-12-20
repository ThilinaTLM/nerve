//! Items dragged from the side panels onto the composer: each becomes a
//! mention chip, like the web's composer reference drops.

use gpui::Context;

use super::Composer;
use crate::composer::mentions::project_relative;
use crate::launches::types::{EntryKind, EntryRef};
use crate::panels::git::GitKey;
use nerve_ui::components::tree::DraggedTreeItems;

impl Composer {
    /// `@launch:<id>` for each dragged launch definition (folders carry none).
    pub(super) fn launches_dropped(
        &mut self,
        items: &DraggedTreeItems<EntryRef>,
        cx: &mut Context<Self>,
    ) {
        for entry in items
            .items
            .iter()
            .filter(|e| e.kind == EntryKind::Definition)
        {
            self.insert_reference(&format!("@launch:{} ", entry.id), cx);
        }
    }

    /// The changed files and folders dragged from the Git panel, by their
    /// project-relative path.
    pub(super) fn changes_dropped(
        &mut self,
        items: &DraggedTreeItems<GitKey>,
        cx: &mut Context<Self>,
    ) {
        let mut seen = Vec::new();
        for key in items.items.iter() {
            let (repo, path, is_dir) = match key {
                GitKey::File(repo, _, path) => (repo, path, false),
                GitKey::Folder(repo, _, path) => (repo, path, true),
                _ => continue,
            };
            let path = project_relative(repo, path);
            if !seen.contains(&path) {
                self.insert_mention(&path, is_dir, cx);
                seen.push(path);
            }
        }
    }
}
