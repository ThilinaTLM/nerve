//! Opening folders dropped on the window (and, later, folders another launch
//! asks to open): what was dropped is shown with a confirmation, and the
//! server is asked whether it has the folder (the web's `DropToOpenHost`).
//! Only with a server on this machine, which sees the same paths.

mod plan;

use std::path::PathBuf;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement,
    Render, SharedString, Window,
};
use nerve_client::contracts::{FilesystemDirectoriesList, FilesystemDirectoriesListParams};
use nerve_ui::components::{
    DialogShell, DialogSize, ModalLayer, ModalOptions, RadioGroup, RadioOption,
};
use nerve_ui::prelude::*;

use self::plan::{Item, Plan, plan};
use crate::hub::Hub;

/// Shows what `paths` offer to open.
pub(crate) fn present(hub: Entity<Hub>, paths: Vec<PathBuf>, window: &mut Window, cx: &mut App) {
    if paths.is_empty() || !crate::files::local::daemon_is_local() {
        return;
    }
    let items: Vec<Item> = paths
        .into_iter()
        .map(|path| Item {
            folder: path.is_dir(),
            path,
        })
        .collect();
    let index = hub.read(cx).index.clone();
    let plan = {
        let index = index.read(cx);
        plan(&items, |path| {
            index
                .at_directory(&path.to_string_lossy())
                .map(|p| (p.id.clone(), p.name.clone()))
        })
    };
    let dialog = cx.new(|cx| DropDialog {
        hub,
        plan,
        pick: 0,
        busy: false,
        error: None,
        focus: cx.focus_handle(),
    });
    ModalLayer::open(dialog, ModalOptions::default(), window, cx);
}

struct DropDialog {
    hub: Entity<Hub>,
    plan: Plan,
    pick: usize,
    busy: bool,
    error: Option<SharedString>,
    focus: FocusHandle,
}

impl DropDialog {
    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.plan.rows.get(self.pick).cloned() else {
            return;
        };
        if self.busy {
            return;
        }
        self.busy = true;
        self.error = None;
        cx.notify();
        let client = self.hub.read(cx).client();
        let directory = row.path.to_string_lossy().into_owned();
        cx.spawn_in(window, async move |this, cx| {
            // The server decides: the folder must exist where it runs.
            let params = FilesystemDirectoriesListParams {
                path: Some(directory.clone()),
                show_hidden: None,
            };
            let listed = client.request::<FilesystemDirectoriesList>(&params).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match listed {
                    Ok(_) => {
                        this.hub.update(cx, |hub, cx| match row.project {
                            Some(id) => hub.select_project(id, cx),
                            None => hub.open_folder(directory, cx),
                        });
                        ModalLayer::close(window, cx);
                    }
                    Err(e) => this.error = Some(e.to_string().into()),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Focusable for DropDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for DropDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let mut dialog = DialogShell::new("drop-to-open", &self.focus, self.plan.title.clone())
            .description(self.plan.description.clone())
            .size(DialogSize::Small);
        match self.plan.rows.as_slice() {
            [] => {}
            [row] => {
                dialog = dialog
                    .child(Label::new(row.path.display().to_string()).color(TextColor::Muted));
            }
            rows => {
                let this = cx.entity();
                let options = rows
                    .iter()
                    .enumerate()
                    .map(|(ix, row)| {
                        RadioOption::new(ix.to_string(), row.name.clone())
                            .detail(row.path.display().to_string())
                    })
                    .collect();
                dialog = dialog.child(
                    RadioGroup::new("drop-folder", "Folder", options, self.pick.to_string())
                        .on_change(move |value, _, cx| {
                            let pick = value.parse().unwrap_or(0);
                            this.update(cx, |this, cx| {
                                this.pick = pick;
                                cx.notify();
                            })
                        }),
                );
            }
        }
        if let Some(error) = self.error.clone() {
            dialog = dialog.child(Label::new(error).color(Tone::Destructive));
        }
        let cancel = Button::new("drop-cancel", "Cancel")
            .on_click(|_, window, cx| ModalLayer::close(window, cx));
        dialog = dialog.footer(cancel);
        let Some(row) = self.plan.rows.get(self.pick) else {
            return dialog;
        };
        let label = if row.project.is_some() {
            "Switch to project"
        } else {
            "Open project"
        };
        let this = cx.entity();
        dialog.footer(
            Button::new("drop-open", label)
                .style(ButtonStyle::Filled)
                .disabled(self.busy)
                .on_click(move |_, window, cx| {
                    this.update(cx, |this, cx| this.confirm(window, cx))
                }),
        )
    }
}
