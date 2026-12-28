//! References inserted into the editor: items dragged from the side panels
//! (each becomes a mention chip, like the web's reference drops), attached
//! files and pasted images.

use std::path::PathBuf;

use gpui::{Context, Entity, ImageFormat, InteractiveElement, Styled};
use nerve_ui::components::tree::DraggedTreeItems;
use nerve_ui::prelude::*;

use super::{PromptEditor, PromptEditorEvent};
use crate::composer::completion::path_reference;
use crate::composer::mentions::project_relative;
use crate::files::FilePath;
use crate::git_ui::pr_card::DraggedPullRequest;
use crate::launches::types::{EntryKind, EntryRef};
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

    /// The daemon is local, so files are referenced where they are.
    pub fn insert_paths(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let text: String = paths
            .iter()
            .map(|p| format!("{} ", path_reference(&p.to_string_lossy())))
            .collect();
        self.insert_reference(&text, cx);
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
        self.uploading += 1;
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            let (mime, bytes) = upload_form(format, bytes);
            nerve_client::upload_attachment(&daemon, name.as_deref(), mime, &bytes).await
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.uploading -= 1;
                match result {
                    Ok(path) => {
                        let text = format!("{} ", path_reference(&path.to_string_lossy()));
                        this.insert_reference(&text, cx);
                    }
                    Err(e) => cx.emit(PromptEditorEvent::Error(format!(
                        "Could not attach the image: {e:#}"
                    ))),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
#[path = "tests/drops.rs"]
mod tests;
