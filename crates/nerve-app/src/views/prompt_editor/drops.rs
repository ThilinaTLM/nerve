//! References inserted into the editor: items dragged from the side panels
//! (each becomes a mention chip, like the web's reference drops), attached
//! files and pasted images.

use std::path::Path;

use gpui::{AsyncApp, Context, Entity, ImageFormat, InteractiveElement, Styled};
use nerve_client::ATTACHMENT_MAX_BYTES;
use nerve_ui::components::tree::DraggedTreeItems;
use nerve_ui::prelude::*;

use super::{PromptEditor, PromptEditorEvent};
use crate::composer::completion::path_reference;
use crate::composer::drafts;
use crate::composer::mentions::project_relative;
use crate::composer::state::Target;
use crate::files::FilePath;
use crate::git_ui::pr_card::DraggedPullRequest;
use crate::launches::types::{EntryKind, EntryRef};
use crate::local_file::{self, LocalFile};
use crate::panels::git::GitKey;

/// The type and bytes a pasted image is saved with. Windows puts a bitmap on
/// the clipboard and some Mac apps a TIFF, which the `read` tool cannot show a
/// model, so those become PNG.
fn upload_form(format: ImageFormat, bytes: Vec<u8>) -> (&'static str, Vec<u8>) {
    let decoder = match format {
        ImageFormat::Bmp => image::ImageFormat::Bmp,
        ImageFormat::Tiff => image::ImageFormat::Tiff,
        _ => return (format.mime_type(), bytes),
    };
    let mut png = std::io::Cursor::new(Vec::new());
    let converted = image::load_from_memory_with_format(&bytes, decoder)
        .and_then(|image| image.write_to(&mut png, image::ImageFormat::Png));
    match converted {
        Ok(()) => (ImageFormat::Png.mime_type(), png.into_inner()),
        Err(error) => {
            tracing::warn!("converting a pasted image: {error}");
            (format.mime_type(), bytes)
        }
    }
}

impl PromptEditor {
    /// Makes `el` a drop target for the editor: Files, Pull Requests,
    /// Launches and Git panel items become mention chips, with the drag-over
    /// tint.
    pub fn with_drops<E: InteractiveElement>(el: E, editor: &Entity<Self>, cx: &gpui::App) -> E {
        let tint = cx.theme().colors.drop_target;
        let files = editor.downgrade();
        let prs = files.clone();
        let launches = files.clone();
        let changes = files.clone();
        el.drag_over::<DraggedTreeItems<FilePath>>(move |style, _, _, _| style.bg(tint))
            .on_drop(move |items: &DraggedTreeItems<FilePath>, _, cx| {
                let _ = files.update(cx, |this, cx| this.mention_dropped(items, cx));
            })
            .drag_over::<DraggedPullRequest>(move |style, _, _, _| style.bg(tint))
            .on_drop(move |pr: &DraggedPullRequest, _, cx| {
                let _ = prs.update(cx, |this, cx| {
                    this.insert_reference(&format!("@{} ", pr.url), cx)
                });
            })
            .drag_over::<DraggedTreeItems<EntryRef>>(move |style, _, _, _| style.bg(tint))
            .on_drop(move |items: &DraggedTreeItems<EntryRef>, _, cx| {
                let _ = launches.update(cx, |this, cx| this.launches_dropped(items, cx));
            })
            .drag_over::<DraggedTreeItems<GitKey>>(move |style, _, _, _| style.bg(tint))
            .on_drop(move |items: &DraggedTreeItems<GitKey>, _, cx| {
                let _ = changes.update(cx, |this, cx| this.changes_dropped(items, cx));
            })
    }

    /// Inserts `@<path> ` at the cursor, a project-relative path or an
    /// absolute one, which the mention recognizer turns into a chip. A
    /// folder ends in `/`, as completion inserts it.
    pub fn insert_mention(&mut self, path: &str, is_dir: bool, cx: &mut Context<Self>) {
        let path = if is_dir && !path.ends_with('/') {
            format!("{path}/")
        } else {
            path.to_string()
        };
        self.insert_reference(&format!("{} ", path_reference(&path)), cx);
    }

    /// Lets the user choose files to attach.
    pub fn attach(&mut self, cx: &mut Context<Self>) {
        let picked = local_file::pick(cx);
        cx.spawn(async move |this, cx| {
            let picked = picked.await;
            let _ = this.update(cx, |this, cx| match picked {
                Ok(files) => this.attach_files(files, cx),
                Err(e) => cx.emit(PromptEditorEvent::Error(format!(
                    "Could not choose files: {e:#}"
                ))),
            });
        })
        .detach();
    }

    /// Attaches files of this machine. A daemon on this machine reads them
    /// where they are; another one gets a copy.
    pub(super) fn attach_files(&mut self, files: Vec<LocalFile>, cx: &mut Context<Self>) {
        let (mut local, mut uploads) = (String::new(), Vec::new());
        for file in files {
            match file.daemon_path() {
                Some(path) => local.push_str(&reference(&path)),
                None => uploads.push(file),
            }
        }
        if !local.is_empty() {
            self.insert_reference(&local, cx);
        }
        if uploads.is_empty() {
            return;
        }
        let daemon = self.hub.read(cx).daemon.clone();
        self.track_upload(cx, async move |cx| {
            let (mut references, mut errors) = (String::new(), Vec::new());
            // One at a time: each is held in memory.
            for file in uploads {
                let name = file.name();
                let stored = async {
                    let (mime, bytes) = file.read(ATTACHMENT_MAX_BYTES, cx).await?;
                    let (daemon, name) = (daemon.clone(), name.clone());
                    cx.background_executor()
                        .spawn(async move {
                            nerve_client::upload_attachment(&daemon, Some(&name), &mime, &bytes)
                                .await
                        })
                        .await
                };
                match stored.await {
                    Ok(path) => references.push_str(&reference(&path)),
                    Err(e) => errors.push(format!("Could not attach {name}: {e:#}")),
                }
            }
            (references, errors)
        });
    }

    /// Inserts `text` at the cursor, a space after a word.
    pub fn insert_reference(&mut self, text: &str, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| {
            let before = &input.text()[..input.cursor_offset()];
            let pad = if before.is_empty() || before.ends_with(char::is_whitespace) {
                ""
            } else {
                " "
            };
            input.insert_at_cursor(&format!("{pad}{text}"), cx);
        });
    }

    /// Mentions the project files dragged here from the Files panel.
    fn mention_dropped(&mut self, items: &DraggedTreeItems<FilePath>, cx: &mut Context<Self>) {
        let files = self.hub.read(cx).files.clone();
        let mentions: Vec<(String, bool)> = items
            .items
            .iter()
            .map(|key| {
                let is_dir = files
                    .read(cx)
                    .cache()
                    .and_then(|c| c.entry(key.as_str()))
                    .is_some_and(|e| e.is_dir());
                (key.as_str().to_string(), is_dir)
            })
            .collect();
        for (path, is_dir) in mentions {
            self.insert_mention(&path, is_dir, cx);
        }
    }

    /// `@launch:<id>` for each dragged launch definition (folders carry none).
    fn launches_dropped(&mut self, items: &DraggedTreeItems<EntryRef>, cx: &mut Context<Self>) {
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
    fn changes_dropped(&mut self, items: &DraggedTreeItems<GitKey>, cx: &mut Context<Self>) {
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

    /// Pasted images have no file: save them through the daemon.
    pub(super) fn upload(
        &mut self,
        name: Option<String>,
        format: ImageFormat,
        bytes: Vec<u8>,
        cx: &mut Context<Self>,
    ) {
        let daemon = self.hub.read(cx).daemon.clone();
        self.track_upload(cx, async move |cx| {
            let task = cx.background_executor().spawn(async move {
                let (mime, bytes) = upload_form(format, bytes);
                nerve_client::upload_attachment(&daemon, name.as_deref(), mime, &bytes).await
            });
            match task.await {
                Ok(path) => (reference(&path), Vec::new()),
                Err(e) => (
                    String::new(),
                    vec![format!("Could not attach the image: {e:#}")],
                ),
            }
        });
    }

    /// Runs `upload`, then inserts the references it returns and reports its
    /// errors. They belong to the conversation it started in: if the editor
    /// shows another one by then, they go to the draft of the first.
    fn track_upload(
        &mut self,
        cx: &mut Context<Self>,
        upload: impl AsyncFnOnce(&AsyncApp) -> (String, Vec<String>) + 'static,
    ) {
        let target = self.context(cx).target;
        self.uploads.push(target.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let (references, errors) = upload(cx).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(at) = this.uploads.iter().position(|t| *t == target) {
                    this.uploads.remove(at);
                }
                let shown = this.context(cx).target == target;
                if !references.is_empty() {
                    match &target {
                        Some(target) if !shown => {
                            drafts::append(target, &references, cx);
                            if let Target::Draft { id, .. } = target {
                                this.hub
                                    .update(cx, |hub, cx| hub.set_draft_has_text(id, true, cx));
                            }
                        }
                        _ => this.insert_reference(&references, cx),
                    }
                }
                if !errors.is_empty() {
                    cx.emit(PromptEditorEvent::Error(errors.join("\n")));
                }
                cx.notify();
            });
        })
        .detach();
    }
}

/// `@<path> `, as [`PromptEditor::insert_reference`] takes it.
fn reference(path: &Path) -> String {
    format!("{} ", path_reference(&path.to_string_lossy()))
}

#[cfg(test)]
#[path = "tests/drops.rs"]
mod tests;
