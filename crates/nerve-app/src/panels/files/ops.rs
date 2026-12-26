//! What the panel does to files: inline create and rename, cut, copy and
//! paste, duplicate, drops, trash, mentions and the system hand-offs. The
//! decisions are in [`plan`](super::plan) and [`undo`](super::undo); this runs them against the
//! shared [`FilesModel`](crate::files::FilesModel) and reports failures.

use crate::files::ImportError;
use nerve_client::contracts::operations::{ProjectOpenEditor, ProjectOpenTerminal};
use nerve_client::contracts::{ProjectEditor, ProjectOpenEditorParams, ProjectOpenTerminalParams};
use std::collections::HashSet;
use std::path::PathBuf;
use web_time::Instant;

use gpui::{App, Context, Window};
use nerve_ui::components::tree::{DropEffect, DropTarget, EditTarget};
use nerve_ui::prelude::*;

use super::clipboard::{self, AppClip, ClipMode, PasteSource};
use super::menu::MenuAction;
use super::plan::{self, DropMode, PathPair};
use super::undo::{self, Done, Step};
use super::{FilesPanel, drop_directory};
use crate::files::paths::{base_name, join_path, parent_path, top_level_paths};
use crate::files::{CreateKind, DeleteMode, FilePath};
use crate::tabs::{FileTab, TabKey};
use crate::views::composer::ComposerHost;

impl FilesPanel {
    // ---------- what is selected ----------

    /// The selected paths, nested ones dropped (they travel with their folder).
    pub(super) fn selected_paths(&self, cx: &App) -> Vec<String> {
        let keys = self.tree.read(cx).model().selected_keys();
        let paths: Vec<String> = keys.iter().map(|k| k.as_str().to_string()).collect();
        top_level_paths(&paths)
    }

    /// `(is_dir, symlink)` of a listed entry.
    pub(super) fn entry_kind(&self, path: &str, cx: &App) -> (bool, bool) {
        self.files
            .read(cx)
            .cache()
            .and_then(|c| c.entry(path))
            .map_or((false, false), |e| (e.is_dir(), e.symlink))
    }

    /// The folder paste and new entries go to for the row under the cursor.
    pub(super) fn cursor_directory(&self, cx: &App) -> String {
        match self.tree.read(cx).model().cursor() {
            Some(key) => self.directory_for(key.as_str(), cx),
            None => String::new(),
        }
    }

    fn directory_for(&self, path: &str, cx: &App) -> String {
        match self.entry_kind(path, cx) {
            (true, false) => path.to_string(),
            _ => parent_path(path).to_string(),
        }
    }

    fn entries_with_kind(&self, paths: &[String], cx: &App) -> Vec<(String, bool)> {
        paths
            .iter()
            .map(|p| (p.clone(), self.entry_kind(p, cx).0))
            .collect()
    }

    /// Names in a folder as last listed, for collision-free copies.
    fn taken_names(&self, directory: &str, cx: &App) -> HashSet<String> {
        self.files
            .read(cx)
            .cache()
            .and_then(|c| c.directory(directory))
            .map(|d| d.entries.iter().map(|e| e.name.clone()).collect())
            .unwrap_or_default()
    }

    fn absolute(&self, path: &str, cx: &App) -> Option<PathBuf> {
        let hub = self.hub.read(cx);
        let project = hub.project(self.files.read(cx).active_project()?, cx)?;
        let root = PathBuf::from(&project.directory);
        Some(if path.is_empty() {
            root
        } else {
            root.join(path)
        })
    }

    // ---------- menu and keys ----------

    pub(super) fn run_menu_action(
        &mut self,
        action: MenuAction,
        paths: Vec<String>,
        directory: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu = None;
        let paths = top_level_paths(&paths);
        let edits = matches!(
            action,
            MenuAction::NewFile | MenuAction::NewFolder | MenuAction::Rename
        );
        match action {
            MenuAction::Open => {
                if let Some(path) = paths.first() {
                    if self.entry_kind(path, cx) == (true, false) {
                        self.toggle_folder(path, cx);
                    } else {
                        self.open_entry(path, cx);
                    }
                }
            }
            MenuAction::NewFile => self.begin_create(&directory, false, window, cx),
            MenuAction::NewFolder => self.begin_create(&directory, true, window, cx),
            MenuAction::Rename => {
                if let Some(path) = paths.first() {
                    self.begin_rename(path, window, cx);
                }
            }
            MenuAction::Duplicate => self.duplicate(paths, cx),
            MenuAction::Cut => self.set_clipboard(ClipMode::Cut, paths, cx),
            MenuAction::Copy => self.set_clipboard(ClipMode::Copy, paths, cx),
            MenuAction::Paste => self.paste(directory, cx),
            MenuAction::Undo => self.undo(window, cx),
            MenuAction::Mention => self.mention(&paths, window, cx),
            MenuAction::OpenDefault => match paths.first() {
                Some(path) => self.open_default(path, cx),
                None => self.open_project_root(cx),
            },
            MenuAction::Reveal => {
                let path = paths.first().map_or("", String::as_str);
                if let Some(absolute) = self.absolute(path, cx) {
                    crate::files::local::show_in_file_manager(&absolute, cx);
                }
            }
            MenuAction::OpenVsCode => {
                self.open_in(Some(ProjectEditor::Vscode), paths.first().cloned(), cx)
            }
            MenuAction::OpenZed => {
                self.open_in(Some(ProjectEditor::Zed), paths.first().cloned(), cx)
            }
            MenuAction::OpenTerminal => self.open_in(None, paths.first().cloned(), cx),
            MenuAction::CopyPath => {
                let path = paths.first().map_or("", String::as_str);
                if let Some(absolute) = self.absolute(path, cx) {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                        absolute.to_string_lossy().into_owned(),
                    ));
                }
            }
            MenuAction::CopyRelativePath => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(paths.join("\n")));
            }
            MenuAction::Trash => self.request_delete(paths, window, cx),
        }
        if !edits {
            self.focus_tree(window, cx);
        }
        cx.notify();
    }

    fn toggle_folder(&mut self, path: &str, cx: &mut Context<Self>) {
        let key = FilePath::new(path);
        self.tree
            .update(cx, |t, cx| t.update_model(cx, |m| m.toggle_expanded(&key)));
    }

    /// Opens a file in a tab.
    pub(super) fn preview_entry(&mut self, path: &str, cx: &mut Context<Self>) {
        if self.entry_kind(path, cx) == (true, true) {
            return;
        }
        self.hub
            .update(cx, |hub, cx| hub.open_file_preview(path, None, cx));
    }

    pub(super) fn open_entry(&mut self, path: &str, cx: &mut Context<Self>) {
        if self.entry_kind(path, cx) == (true, true) {
            return;
        }
        self.hub.update(cx, |hub, cx| hub.open_file(path, None, cx));
    }

    /// "Open in default app" (or, with a remote daemon, "Open a copy").
    fn open_default(&mut self, path: &str, cx: &mut Context<Self>) {
        if self.entry_kind(path, cx) == (true, true) {
            return;
        }
        if crate::files::local::daemon_is_local() {
            if let Some(absolute) = self.absolute(path, cx) {
                crate::files::local::open_with_default_app(&absolute, cx);
            }
        } else if let Some(project) = self.files.read(cx).active_project().map(str::to_string) {
            let target = self.hub.read(cx).daemon.clone();
            crate::files::open::open_copy(target, project, path.to_string(), cx);
        }
    }

    /// Has the daemon open `path` (the project without one) in `editor`, or
    /// in a terminal.
    fn open_in(
        &mut self,
        editor: Option<ProjectEditor>,
        path: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(project_id) = self.files.read(cx).active_project().map(str::to_string) else {
            return;
        };
        let client = self.hub.read(cx).client();
        cx.spawn(async move |this, cx| {
            let result = match editor {
                Some(editor) => client
                    .request::<ProjectOpenEditor>(&ProjectOpenEditorParams {
                        project_id,
                        editor,
                        path,
                    })
                    .await
                    .map(drop),
                None => client
                    .request::<ProjectOpenTerminal>(&ProjectOpenTerminalParams { project_id, path })
                    .await
                    .map(drop),
            };
            if let Err(e) = result {
                let _ = this.update(cx, |this, cx| this.say(e.to_string(), true, cx));
            }
        })
        .detach();
    }

    fn open_project_root(&mut self, cx: &mut Context<Self>) {
        if let Some(absolute) = self.absolute("", cx) {
            crate::files::local::open_with_default_app(&absolute, cx);
        }
    }

    // ---------- inline create and rename ----------

    /// Opens the name field for a new file or folder in `directory`.
    pub(super) fn begin_create(
        &mut self,
        directory: &str,
        branch: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.shared.borrow_mut().siblings = self.taken_names(directory, cx);
        let parent = (!directory.is_empty()).then(|| FilePath::new(directory));
        self.tree
            .update(cx, |t, cx| t.begin_create(parent, branch, window, cx));
    }

    pub(super) fn begin_rename(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.shared.borrow_mut().siblings = self.taken_names(parent_path(path), cx);
        let key = FilePath::new(path);
        self.tree
            .update(cx, |t, cx| t.begin_rename(&key, window, cx));
    }

    pub(super) fn rename_cursor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cursor = self.tree.read(cx).model().cursor().cloned();
        if let Some(key) = cursor {
            self.begin_rename(key.as_str(), window, cx);
        }
    }

    pub(super) fn commit_edit(
        &mut self,
        target: &EditTarget<FilePath>,
        text: &str,
        cx: &mut Context<Self>,
    ) {
        match target {
            EditTarget::Create { parent, branch } => {
                let directory = parent.as_ref().map_or("", FilePath::as_str);
                let kind = if *branch {
                    CreateKind::Directory
                } else {
                    CreateKind::File
                };
                let what = if *branch { "folder" } else { "file" };
                let task = self
                    .files
                    .update(cx, |f, cx| f.create(directory, text, kind, cx));
                cx.spawn(async move |this, cx| {
                    let result = task.await;
                    let _ = this.update(cx, |this, cx| match result {
                        Ok(entry) => {
                            this.pending_select = Some((entry.path, Instant::now()));
                            this.sync_tree(cx);
                        }
                        Err(e) => this.say(
                            format!(
                                "Could not create {what}: {}",
                                crate::files::paths::describe_operation_error(&e)
                            ),
                            true,
                            cx,
                        ),
                    });
                })
                .detach();
            }
            EditTarget::Rename(key) => {
                let from = key.as_str().to_string();
                let to = join_path(parent_path(&from), text);
                self.run_pairs(
                    vec![(DropMode::Move, PathPair { from, to })],
                    "rename",
                    true,
                    cx,
                );
            }
        }
    }

    // ---------- clipboard ----------

    pub(super) fn set_clipboard(
        &mut self,
        mode: ClipMode,
        paths: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        let Some(root) = self.absolute("", cx) else {
            return;
        };
        let clip = AppClip::new(mode, self.entries_with_kind(&paths, cx), &root);
        clipboard::write_os(&clip, cx);
        self.clip = Some(clip);
        self.refresh_shared(cx);
        cx.notify();
    }

    /// Pastes into `directory`: what the panel cut or copied, or files copied
    /// in a file manager.
    pub(super) fn paste(&mut self, directory: String, cx: &mut Context<Self>) {
        let (text, os_paths) = clipboard::read_os(cx);
        match clipboard::classify_paste(self.clip.as_ref(), text.as_deref(), &os_paths) {
            PasteSource::Nothing => {}
            PasteSource::External(paths) => self.paste_external(&directory, paths, cx),
            PasteSource::InApp => {
                let Some(clip) = self.clip.clone() else {
                    return;
                };
                let sources: Vec<String> = clip.entries.iter().map(|(p, _)| p.clone()).collect();
                match clip.mode {
                    ClipMode::Cut => match plan::plan_drop(&sources, &directory, DropMode::Move) {
                        Ok(pairs) => {
                            self.clip = None;
                            let jobs = pairs.into_iter().map(|p| (DropMode::Move, p)).collect();
                            self.run_pairs(jobs, "move", false, cx);
                        }
                        Err(reason) => self.say(reason, false, cx),
                    },
                    ClipMode::Copy => match plan::plan_drop(&sources, &directory, DropMode::Copy) {
                        Ok(_) => {
                            let jobs = self.plan_copies(&clip.entries, &directory, cx);
                            self.run_pairs(jobs, "copy", false, cx);
                        }
                        Err(reason) => self.say(reason, false, cx),
                    },
                }
                self.expand_directory(&directory, cx);
            }
        }
    }

    fn expand_directory(&mut self, directory: &str, cx: &mut Context<Self>) {
        if directory.is_empty() {
            return;
        }
        let key = FilePath::new(directory);
        self.tree
            .update(cx, |t, cx| t.update_model(cx, |m| m.expand(&key)));
    }

    /// The copies of `sources` in `directory`, under names free there.
    fn plan_copies(
        &self,
        sources: &[(String, bool)],
        directory: &str,
        cx: &App,
    ) -> Vec<(DropMode, PathPair)> {
        let mut taken = self.taken_names(directory, cx);
        plan::plan_copy_names(sources, directory, &mut taken)
            .into_iter()
            .map(|p| (DropMode::Copy, p))
            .collect()
    }

    pub(super) fn duplicate(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
        let mut parents: Vec<String> = Vec::new();
        for path in &paths {
            let parent = parent_path(path).to_string();
            if !parents.contains(&parent) {
                parents.push(parent);
            }
        }
        let mut jobs = Vec::new();
        for parent in parents {
            let group: Vec<String> = paths
                .iter()
                .filter(|p| parent_path(p) == parent)
                .cloned()
                .collect();
            let sources = self.entries_with_kind(&group, cx);
            jobs.extend(self.plan_copies(&sources, &parent, cx));
        }
        self.run_pairs(jobs, "duplicate", false, cx);
    }

    // ---------- drops ----------

    pub(super) fn drop_items(
        &mut self,
        target: &DropTarget<FilePath>,
        items: &[FilePath],
        effect: DropEffect,
        cx: &mut Context<Self>,
    ) {
        let directory = drop_directory(target).to_string();
        let sources: Vec<String> = items.iter().map(|k| k.as_str().to_string()).collect();
        let sources = top_level_paths(&sources);
        match effect {
            DropEffect::Move => match plan::plan_drop(&sources, &directory, DropMode::Move) {
                Ok(pairs) => {
                    let jobs = pairs.into_iter().map(|p| (DropMode::Move, p)).collect();
                    self.run_pairs(jobs, "move", false, cx);
                }
                Err(reason) => self.say(reason, false, cx),
            },
            DropEffect::Copy => match plan::plan_drop(&sources, &directory, DropMode::Copy) {
                Ok(_) => {
                    let entries = self.entries_with_kind(&sources, cx);
                    let jobs = self.plan_copies(&entries, &directory, cx);
                    self.run_pairs(jobs, "copy", false, cx);
                }
                Err(reason) => self.say(reason, false, cx),
            },
            DropEffect::None | DropEffect::Link => return,
        }
        self.expand_directory(&directory, cx);
    }

    /// Files dropped from the OS are copied into the folder; names that are
    /// taken ask to replace them.
    pub(super) fn drop_external(
        &mut self,
        target: &DropTarget<FilePath>,
        paths: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        let directory = drop_directory(target).to_string();
        self.expand_directory(&directory, cx);
        let paths = paths.to_vec();
        let task = self.files.update(cx, |f, cx| {
            f.import(&directory, paths.clone(), Some(false), cx)
        });
        let project = self.files.read(cx).active_project().map(str::to_string);
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(_) => {}
                Err(ImportError::Exists(message)) => {
                    this.ask_to_replace(project, directory, paths, message, window, cx)
                }
                Err(ImportError::Failed(e)) => this.say(e, true, cx),
            });
        })
        .detach();
    }

    fn ask_to_replace(
        &mut self,
        project: Option<String>,
        directory: String,
        paths: Vec<PathBuf>,
        message: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let panel = cx.entity().downgrade();
        ConfirmDialog::open(
            Confirm {
                title: "Replace existing files?".into(),
                description: Some(message.into()),
                confirm_label: "Replace".into(),
                destructive: false,
            },
            move |_, cx| {
                let (project, directory, paths) =
                    (project.clone(), directory.clone(), paths.clone());
                let _ = panel.update(cx, |this, cx| {
                    // The question was about this project's folder.
                    if this.files.read(cx).active_project() == project.as_deref() {
                        this.upload(&directory, paths, Some(true), cx);
                    }
                });
            },
            window,
            cx,
        );
    }

    /// Files copied in a file manager keep both under `name copy`.
    fn paste_external(&mut self, directory: &str, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if !paths.is_empty() {
            self.upload(directory, paths, None, cx);
        }
    }

    fn upload(
        &mut self,
        directory: &str,
        paths: Vec<PathBuf>,
        replace: Option<bool>,
        cx: &mut Context<Self>,
    ) {
        let task = self
            .files
            .update(cx, |f, cx| f.import(directory, paths, replace, cx));
        cx.spawn(async move |this, cx| {
            if let Err(ImportError::Exists(e) | ImportError::Failed(e)) = task.await {
                let _ = this.update(cx, |this, cx| this.say(e, true, cx));
            }
        })
        .detach();
    }

    // ---------- moves and copies ----------

    /// Runs moves and copies one after another, marking their sources as
    /// busy meanwhile. What completed becomes one undo step.
    pub(super) fn run_pairs(
        &mut self,
        jobs: Vec<(DropMode, PathPair)>,
        verb: &'static str,
        select_result: bool,
        cx: &mut Context<Self>,
    ) {
        if jobs.is_empty() {
            return;
        }
        let Some(project) = self.files.read(cx).active_project().map(str::to_string) else {
            return;
        };
        let sources: Vec<String> = jobs.iter().map(|(_, p)| p.from.clone()).collect();
        let subject = describe_subject(&sources);
        self.set_pending(&sources, true, cx);
        let files = self.files.clone();
        let total = jobs.len();
        cx.spawn(async move |this, cx| {
            let mut done: Vec<Done> = Vec::new();
            let mut failure: Option<String> = None;
            for (mode, pair) in jobs {
                let task = files.update(cx, |files, cx| match mode {
                    DropMode::Move => files.move_entry(&project, &pair.from, &pair.to, cx),
                    DropMode::Copy => files.copy_entry(&project, &pair.from, &pair.to, cx),
                });
                match task.await {
                    Ok(entry) => done.push(Done::new(mode, pair.from, &entry)),
                    Err(e) => {
                        failure = Some(crate::files::paths::describe_operation_error(&e));
                        break;
                    }
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.set_pending(&sources, false, cx);
                if select_result && let Some(last) = done.last() {
                    this.pending_select = Some((last.to.clone(), Instant::now()));
                    this.sync_tree(cx);
                }
                if let Some(reason) = failure {
                    let text = if done.is_empty() {
                        format!("Could not {verb} {subject}: {reason}")
                    } else {
                        format!("Did {verb} {} of {total} items: {reason}", done.len())
                    };
                    this.say(text, true, cx);
                }
                this.undo.push(&project, Step { verb, done });
            });
        })
        .detach();
    }

    // ---------- undo ----------

    /// What Undo would reverse in the open project ("Undo move").
    pub(super) fn undo_label(&self, cx: &App) -> Option<String> {
        let step = self.undo.last(self.files.read(cx).active_project()?)?;
        Some(format!("Undo {}", step.verb))
    }

    /// Reverses the last move, rename or copy. A copy with unsaved changes
    /// in an open tab asks first.
    pub(super) fn undo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // One at a time: a running operation may be about to add a step.
        if !self.shared.borrow().pending.is_empty() {
            return;
        }
        let Some(project) = self.files.read(cx).active_project().map(str::to_string) else {
            return;
        };
        let Some(step) = self.undo.last(&project) else {
            return;
        };
        let prefix = FileTab::new(&project, "", None).id();
        let edited: Vec<String> = self
            .hub
            .read(cx)
            .dirty_file_keys(cx)
            .into_iter()
            .filter_map(|key| match key {
                TabKey::File(id) => id.strip_prefix(&prefix).map(str::to_string),
                _ => None,
            })
            .collect();
        let Some(copy) = step.edited_copy(&edited) else {
            self.run_undo(project, cx);
            return;
        };
        let description = format!(
            "“{}” has unsaved changes. Undo moves the copy to the trash without them.",
            base_name(copy)
        );
        let panel = cx.entity().downgrade();
        ConfirmDialog::open(
            Confirm {
                title: format!("Undo {}?", step.verb).into(),
                description: Some(description.into()),
                confirm_label: "Move to Trash".into(),
                destructive: true,
            },
            move |_, cx| {
                let project = project.clone();
                let _ = panel.update(cx, |p, cx| p.run_undo(project, cx));
            },
            window,
            cx,
        );
    }

    /// Checks the last step against fresh listings, then reverses it from
    /// its end. A step that cannot be reversed any more is dropped; one that
    /// fails part-way keeps what is left.
    fn run_undo(&mut self, project: String, cx: &mut Context<Self>) {
        let Some(mut step) = self.undo.pop(&project) else {
            return;
        };
        let busy: Vec<String> = step.done.iter().map(|d| d.to.clone()).collect();
        self.set_pending(&busy, true, cx);
        let files = self.files.clone();
        cx.spawn(async move |this, cx| {
            let listings = files
                .update(cx, |files, cx| {
                    files.read_directories(&project, step.directories(), cx)
                })
                .await;
            let mut restored = None;
            let failure = match listings.map(|l| undo::check(&step, &l)) {
                Err(e) => Some(e),
                Ok(Err(reason)) => {
                    step.done.clear();
                    Some(reason)
                }
                Ok(Ok(())) => {
                    let mut failure = None;
                    while let Some(done) = step.done.last() {
                        let result = match done.mode {
                            DropMode::Move => files
                                .update(cx, |files, cx| {
                                    files.move_entry(&project, &done.to, &done.from, cx)
                                })
                                .await
                                .map(|entry| restored = Some(entry.path)),
                            DropMode::Copy => files
                                .update(cx, |files, cx| {
                                    let copy = vec![done.to.clone()];
                                    files.delete(&project, copy, DeleteMode::Trash, cx)
                                })
                                .await
                                .map(|_| ()),
                        };
                        if let Err(e) = result {
                            failure = Some(crate::files::paths::describe_operation_error(&e));
                            break;
                        }
                        step.done.pop();
                    }
                    failure
                }
            };
            let _ = this.update(cx, |this, cx| {
                this.set_pending(&busy, false, cx);
                if let Some(reason) = failure {
                    this.say(
                        format!("Could not undo the {}: {reason}", step.verb),
                        true,
                        cx,
                    );
                }
                this.undo.push(&project, step);
                if this.project.as_deref() == Some(&project)
                    && let Some(path) = restored
                {
                    this.pending_select = Some((path, Instant::now()));
                    this.sync_tree(cx);
                }
            });
        })
        .detach();
    }

    fn set_pending(&mut self, paths: &[String], on: bool, cx: &mut Context<Self>) {
        {
            let mut shared = self.shared.borrow_mut();
            for path in paths {
                if on {
                    shared.pending.insert(path.clone());
                } else {
                    shared.pending.remove(path);
                }
            }
        }
        self.refresh_shared(cx);
        cx.notify();
    }

    // ---------- trash ----------

    /// Removes `paths` to the trash; several ask first.
    pub(super) fn request_delete(
        &mut self,
        paths: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if paths.is_empty() {
            return;
        }
        if !plan::needs_delete_confirmation(paths.len()) {
            self.trash(paths, cx);
            return;
        }
        let names: Vec<&str> = paths.iter().map(|p| base_name(p)).collect();
        let (title, description, confirm_label) = plan::delete_prompt(&names, false);
        let panel = cx.entity().downgrade();
        ConfirmDialog::open(
            Confirm {
                title: title.into(),
                description: Some(description.into()),
                confirm_label: confirm_label.into(),
                destructive: true,
            },
            move |_, cx| {
                let paths = paths.clone();
                let _ = panel.update(cx, |p, cx| p.trash(paths, cx));
            },
            window,
            cx,
        );
    }

    fn trash(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
        let Some(project) = self.files.read(cx).active_project().map(str::to_string) else {
            return;
        };
        let subject = describe_subject(&paths);
        self.set_pending(&paths, true, cx);
        let task = self.files.update(cx, |f, cx| {
            f.delete(&project, paths.clone(), DeleteMode::Trash, cx)
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.set_pending(&paths, false, cx);
                if let Err(e) = result {
                    this.say(
                        format!("Could not move {subject} to the trash: {e}"),
                        true,
                        cx,
                    );
                }
            });
        })
        .detach();
    }

    // ---------- mentions ----------

    pub(super) fn mention(
        &mut self,
        paths: &[String],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for path in paths {
            let is_dir = self.entry_kind(path, cx).0;
            if !ComposerHost::insert_mention(path, is_dir, window, cx) {
                self.say("Open a conversation to mention files.", false, cx);
                return;
            }
        }
    }
}

fn describe_subject(paths: &[String]) -> String {
    match paths {
        [one] => format!("“{}”", base_name(one)),
        many => format!("{} items", many.len()),
    }
}
