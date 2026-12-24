//! Undo for moves, renames and copies: one step per user action, per project,
//! in memory. A move is undone by moving back, a copy by moving the copy to
//! the trash, so undo never overwrites or permanently deletes anything.
//! [`check`] decides on fresh listings whether a step can still be reversed;
//! `ops` runs it.

use std::collections::{HashMap, VecDeque};

use super::plan::DropMode;
use crate::files::cache::{Entry, EntryKind};
use crate::files::paths::{base_name, is_same_or_descendant, parent_path};

/// Steps kept per project.
const MAX_STEPS: usize = 20;

/// One completed move or copy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Done {
    pub mode: DropMode,
    pub from: String,
    /// Where the entry is now.
    pub to: String,
    kind: EntryKind,
    symlink: bool,
}

impl Done {
    pub fn new(mode: DropMode, from: String, entry: &Entry) -> Self {
        Self {
            mode,
            from,
            to: entry.path.clone(),
            kind: entry.kind,
            symlink: entry.symlink,
        }
    }
}

/// One user action: everything it moved or copied, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// "move", "rename", "copy" or "duplicate".
    pub verb: &'static str,
    pub done: Vec<Done>,
}

impl Step {
    /// The folders [`check`] needs listed.
    pub fn directories(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for done in &self.done {
            let back = (done.mode == DropMode::Move).then_some(&done.from);
            for path in [Some(&done.to), back].into_iter().flatten() {
                let parent = parent_path(path).to_string();
                if !out.contains(&parent) {
                    out.push(parent);
                }
            }
        }
        out
    }

    /// Of `edited` (files with unsaved changes), the first one that undoing
    /// would move to the trash.
    pub fn edited_copy<'a>(&self, edited: &'a [String]) -> Option<&'a str> {
        edited
            .iter()
            .find(|path| {
                self.done
                    .iter()
                    .any(|d| d.mode == DropMode::Copy && is_same_or_descendant(path, &d.to))
            })
            .map(String::as_str)
    }
}

/// The steps of each project, newest last.
#[derive(Default)]
pub struct UndoStack(HashMap<String, VecDeque<Step>>);

impl UndoStack {
    pub fn push(&mut self, project: &str, step: Step) {
        if step.done.is_empty() {
            return;
        }
        let steps = self.0.entry(project.to_string()).or_default();
        steps.push_back(step);
        if steps.len() > MAX_STEPS {
            steps.pop_front();
        }
    }

    pub fn last(&self, project: &str) -> Option<&Step> {
        self.0.get(project)?.back()
    }

    pub fn pop(&mut self, project: &str) -> Option<Step> {
        self.0.get_mut(project)?.pop_back()
    }
}

/// Whether `step` can be reversed: everything it made is still there with
/// the same kind, and the places to move back to are free. `listings` holds
/// the entries of [`Step::directories`]; a missing one is a folder that no
/// longer exists. The error says why not.
pub fn check(step: &Step, listings: &HashMap<String, Vec<Entry>>) -> Result<(), String> {
    let find = |path: &str| {
        listings
            .get(parent_path(path))
            .and_then(|entries| entries.iter().find(|e| e.path == path))
    };
    for done in &step.done {
        match find(&done.to) {
            None => return Err(format!("“{}” is no longer there.", base_name(&done.to))),
            Some(now) if now.kind != done.kind || now.symlink != done.symlink => {
                return Err(format!(
                    "“{}” was replaced by something else.",
                    base_name(&done.to)
                ));
            }
            Some(_) => {}
        }
        if done.mode == DropMode::Copy {
            continue;
        }
        let parent = parent_path(&done.from);
        if !listings.contains_key(parent) {
            return Err(format!(
                "The folder “{}” no longer exists.",
                base_name(parent)
            ));
        }
        if find(&done.from).is_some() {
            return Err(format!(
                "There is a new “{}” in the old place.",
                base_name(&done.from)
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/undo.rs"]
mod tests;
