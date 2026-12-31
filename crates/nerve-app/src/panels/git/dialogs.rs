//! The Git panel's dialogs: stashes (list, apply, drop), new worktree and
//! remove worktree. Ports `GitStashDialog.svelte`,
//! `GitWorktreeCreateDialog.svelte` and `GitWorktreeRemoveDialog.svelte`.
//! Failures go to the header notifications.

use gpui::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder,
    rems,
};
use nerve_client::contracts::operations::{
    GitRepoDetailGet, GitStashApply, GitStashDrop, GitWorktreeCreate, GitWorktreeRemove,
};
use nerve_client::contracts::{
    GitRepoDetailGetParams, GitRepoDetailGetResultStashesItem as Stash, GitStashApplyParams,
    GitWorktreeCreateParams, GitWorktreeRemoveParams,
};
use nerve_ui::components::{DialogShell, DialogSize, ModalLayer, ModalOptions, Switch};
use nerve_ui::prelude::*;
use nerve_ui::text_area::TextArea;
use nerve_ui::{IconSize, Spinner};

use super::ops::message;
use super::remote::{
    group_checked_out, is_valid_worktree_id, unique_worktree_id, worktree_id_from_branch,
    worktree_preview, worktree_problem,
};
use super::repos::{Group, taken_folders};
use crate::git::GitRepo;
use crate::hub::Hub;
use crate::notifications::Level;

/// Most stashes listed.
const LIMIT: usize = 100;

fn notify(hub: &Entity<Hub>, title: &str, detail: String, cx: &mut App) {
    hub.update(cx, |s, cx| s.notify(Level::Error, title, detail, cx));
}

// ---------- stashes ----------

pub struct StashDialog {
    hub: Entity<Hub>,
    project: String,
    repo: String,
    name: String,
    stashes: Vec<Stash>,
    /// The stash being applied or dropped.
    busy: Option<String>,
    confirming: Option<String>,
    focus: FocusHandle,
}

impl StashDialog {
    pub fn open(
        hub: Entity<Hub>,
        project: String,
        repo: &GitRepo,
        stashes: Vec<Stash>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let name = repo.name.clone();
        let path = repo.relative_path.clone();
        let dialog = cx.new(|cx| Self {
            hub,
            project,
            repo: path,
            name,
            stashes,
            busy: None,
            confirming: None,
            focus: cx.focus_handle(),
        });
        ModalLayer::open(dialog, ModalOptions::default(), window, cx);
    }

    fn mutate(&mut self, stash: &Stash, drop: bool, cx: &mut Context<Self>) {
        if self.busy.is_some() {
            return;
        }
        self.busy = Some(stash.hash.clone());
        self.confirming = None;
        cx.notify();
        let params = GitStashApplyParams {
            expected_hash: stash.hash.clone(),
            index: stash.index,
            project_id: self.project.clone(),
            repo: self.repo.clone(),
        };
        let client = self.hub.read(cx).workbench.clone();
        let hub = self.hub.clone();
        let (project, repo) = (self.project.clone(), self.repo.clone());
        cx.spawn(async move |this, cx| {
            let result = if drop {
                client.request::<GitStashDrop>(&params).await.map(drop_ok)
            } else {
                client.request::<GitStashApply>(&params).await.map(drop_ok)
            };
            let failure = result.err().map(|e| message(&e));
            let list = client
                .request::<GitRepoDetailGet>(&GitRepoDetailGetParams {
                    project_id: project,
                    repo,
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(detail) = failure {
                    notify(
                        &hub,
                        if drop {
                            "Could not drop the stash"
                        } else {
                            "Could not apply the stash"
                        },
                        detail,
                        cx,
                    );
                }
                if let Ok(detail) = list {
                    this.stashes = detail.stashes;
                }
                this.busy = None;
                cx.notify();
            });
        })
        .detach();
    }
}

fn drop_ok<T>(_: T) {}

impl Focusable for StashDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for StashDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        let this = cx.entity().downgrade();
        let count = self.stashes.len();
        let rows = self.stashes.iter().take(LIMIT).map(|stash| {
            let busy = self.busy.as_ref() == Some(&stash.hash);
            let confirming = self.confirming.as_ref() == Some(&stash.hash);
            let disabled = self.busy.is_some();
            let key = stash.hash.clone();
            let (apply, drop_request, confirm, cancel) = (
                (this.clone(), stash.clone()),
                (this.clone(), stash.hash.clone()),
                (this.clone(), stash.clone()),
                this.clone(),
            );
            h_flex()
                .gap_2()
                .px_2()
                .py_1()
                .rounded_md()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(stash.message.clone()))
                        .child(
                            Label::new(format!("{} \u{b7} {}", stash.ref_, stash.relative_date))
                                .role(TextRole::Caption)
                                .color(TextColor::Muted),
                        ),
                )
                .child(if busy {
                    Spinner::new().size(IconSize::Small).into_any_element()
                } else if confirming {
                    h_flex()
                        .gap_1()
                        .child(
                            Button::new(("stash-cancel", stash.index as usize), "Cancel")
                                .size(ControlSize::Compact)
                                .style(ButtonStyle::Outlined)
                                .on_click(move |_, _, cx| {
                                    let _ = cancel.update(cx, |d, cx| {
                                        d.confirming = None;
                                        cx.notify();
                                    });
                                }),
                        )
                        .child(
                            Button::new(("stash-confirm", stash.index as usize), "Drop")
                                .size(ControlSize::Compact)
                                .style(ButtonStyle::Destructive)
                                .on_click(move |_, _, cx| {
                                    let (this, stash) = &confirm;
                                    let _ = this.update(cx, |d, cx| d.mutate(stash, true, cx));
                                }),
                        )
                        .into_any_element()
                } else {
                    h_flex()
                        .gap_0p5()
                        .child(
                            IconButton::new(
                                ("stash-apply", stash.index as usize),
                                IconName::ArchiveRestore,
                                "Apply stash",
                            )
                            .size(ControlSize::Small)
                            .disabled(disabled)
                            .on_click(move |_, _, cx| {
                                let (this, stash) = &apply;
                                let _ = this.update(cx, |d, cx| d.mutate(stash, false, cx));
                            }),
                        )
                        .child(
                            IconButton::new(
                                ("stash-drop", stash.index as usize),
                                IconName::Trash2,
                                "Drop stash",
                            )
                            .size(ControlSize::Small)
                            .disabled(disabled)
                            .on_click(move |_, _, cx| {
                                let (this, hash) = &drop_request;
                                let hash = hash.clone();
                                let _ = this.update(cx, |d, cx| {
                                    d.confirming = Some(hash);
                                    cx.notify();
                                });
                            }),
                        )
                        .into_any_element()
                })
                .when(confirming, |el| el.bg(c.destructive.background))
                .id(SharedString::from(format!("stash-{key}")))
        });
        DialogShell::new("git-stash-dialog", &self.focus, "Stashes")
            .size(DialogSize::Medium)
            .context(format!("{} \u{b7} {count}", self.name))
            .child(if count == 0 {
                div()
                    .py_6()
                    .flex()
                    .justify_center()
                    .child(Label::new("No stashes").color(TextColor::Muted))
                    .into_any_element()
            } else {
                v_flex()
                    .id("git-stash-list")
                    .mx(rems(-0.5))
                    .gap_0p5()
                    .children(rows)
                    .when(count > LIMIT, |el| {
                        el.child(
                            Label::new(format!("Showing the first {LIMIT} of {count} stashes."))
                                .color(TextColor::Muted),
                        )
                    })
                    .into_any_element()
            })
    }
}

// ---------- new worktree ----------

pub struct WorktreeCreateDialog {
    hub: Entity<Hub>,
    project: String,
    group: Group,
    multi_repo: bool,
    branch: Entity<TextArea>,
    id: Entity<TextArea>,
    busy: bool,
    focus: FocusHandle,
    focused: bool,
    _subscriptions: Vec<Subscription>,
}

impl WorktreeCreateDialog {
    pub fn open(
        hub: Entity<Hub>,
        project: String,
        group: Group,
        multi_repo: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let dialog = cx.new(|cx| {
            let branch = cx.new(|cx| {
                TextArea::new(cx)
                    .placeholder("Existing or new branch name")
                    .single_line(true)
            });
            let id = cx.new(|cx| {
                TextArea::new(cx)
                    .placeholder("From the branch name")
                    .single_line(true)
            });
            let subscriptions = vec![
                cx.observe(&branch, |_: &mut Self, _, cx| cx.notify()),
                cx.observe(&id, |_: &mut Self, _, cx| cx.notify()),
                cx.subscribe_in(
                    &branch,
                    window,
                    |this, _, e: &nerve_ui::TextAreaEvent, window, cx| {
                        if matches!(e, nerve_ui::TextAreaEvent::Submit) {
                            this.submit(window, cx);
                        }
                    },
                ),
            ];
            Self {
                hub,
                project,
                group,
                multi_repo,
                branch,
                id,
                busy: false,
                focus: cx.focus_handle(),
                focused: false,
                _subscriptions: subscriptions,
            }
        });
        ModalLayer::open(
            dialog,
            ModalOptions {
                keep_on_outside_click: true,
                ..Default::default()
            },
            window,
            cx,
        );
    }

    /// The typed branch and id, the default id, the id in effect, and the
    /// reason they cannot be used.
    fn values(&self, cx: &App) -> (String, String, String, Option<String>) {
        let branch = self.branch.read(cx).text().trim().to_string();
        let typed = self.id.read(cx).text().trim().to_string();
        let taken = taken_folders(&self.group);
        let default = worktree_id_from_branch(&branch, &self.group.primary().name, self.multi_repo);
        let default = unique_worktree_id(&default, &taken);
        let effective = if typed.is_empty() {
            default.clone()
        } else {
            typed.clone()
        };
        let elsewhere = group_checked_out(&self.group).get(&branch).cloned();
        let problem = worktree_problem(&branch, &typed, &effective, &taken, elsewhere.as_deref());
        (branch, default, effective, problem)
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (branch, _, _, problem) = self.values(cx);
        if self.busy || branch.is_empty() || problem.is_some() {
            return;
        }
        let typed = self.id.read(cx).text().trim().to_string();
        self.busy = true;
        cx.notify();
        let params = GitWorktreeCreateParams {
            branch,
            id: (!typed.is_empty() && is_valid_worktree_id(&typed)).then_some(typed),
            project_id: self.project.clone(),
            repo: self.group.primary().relative_path.clone(),
        };
        let client = self.hub.read(cx).workbench.clone();
        let hub = self.hub.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = client.request::<GitWorktreeCreate>(&params).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(_) => ModalLayer::close(window, cx),
                    Err(e) => notify(&hub, "Could not create the worktree", message(&e), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Focusable for WorktreeCreateDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for WorktreeCreateDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        if !std::mem::replace(&mut self.focused, true) {
            window.focus(&self.branch.focus_handle(cx), cx);
        }
        let (branch, default, effective, problem) = self.values(cx);
        let primary = self.group.primary();
        let on_branch = problem.is_some() && group_checked_out(&self.group).contains_key(&branch);
        let this = cx.entity().downgrade();
        let typed_id = !self.id.read(cx).text().trim().is_empty();
        DialogShell::new("git-worktree-create", &self.focus, "New worktree")
            .size(DialogSize::Small)
            .context(primary.name.clone())
            .child(
                TextInput::new(&self.branch)
                    .label("Branch")
                    .hint(format!("A new branch starts from {}", primary.base_branch))
                    .error(problem.clone().filter(|_| on_branch)),
            )
            .child(
                TextInput::new(&self.id)
                    .label("Folder name")
                    .hint(worktree_preview(primary, &effective))
                    .error(problem.filter(|_| !on_branch && (typed_id || !branch.is_empty()))),
            )
            .footer(
                Button::new("worktree-cancel", "Cancel")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                Button::new("worktree-create", "Create worktree")
                    .style(ButtonStyle::Solid)
                    .disabled(branch.is_empty() || self.busy || default.is_empty() && !typed_id)
                    .on_click(move |_, window, cx| {
                        let _ = this.update(cx, |d, cx| d.submit(window, cx));
                    }),
            )
    }
}

// ---------- remove worktree ----------

pub struct WorktreeRemoveDialog {
    hub: Entity<Hub>,
    project: String,
    target: GitRepo,
    delete_branch: bool,
    busy: bool,
    focus: FocusHandle,
}

impl WorktreeRemoveDialog {
    pub fn open(
        hub: Entity<Hub>,
        project: String,
        target: GitRepo,
        window: &mut Window,
        cx: &mut App,
    ) {
        let dialog = cx.new(|cx| Self {
            hub,
            project,
            target,
            delete_branch: false,
            busy: false,
            focus: cx.focus_handle(),
        });
        ModalLayer::open(dialog, ModalOptions::default(), window, cx);
    }

    /// The base branch is never deleted.
    fn branch_name(&self) -> Option<&str> {
        self.target
            .current_branch
            .as_deref()
            .filter(|b| *b != self.target.base_branch)
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        cx.notify();
        let params = GitWorktreeRemoveParams {
            delete_branch: self.delete_branch && self.branch_name().is_some(),
            force: self.target.change_count > 0,
            project_id: self.project.clone(),
            repo: self.target.relative_path.clone(),
        };
        let client = self.hub.read(cx).workbench.clone();
        let hub = self.hub.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = client.request::<GitWorktreeRemove>(&params).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match result {
                    Ok(_) => ModalLayer::close(window, cx),
                    Err(e) => notify(&hub, "Could not remove the worktree", message(&e), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Focusable for WorktreeRemoveDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for WorktreeRemoveDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let t = &self.target;
        let dirty = t.change_count > 0;
        let this = cx.entity().downgrade();
        let toggle = this.clone();
        let c = cx.theme().colors.clone();
        DialogShell::new("git-worktree-remove", &self.focus, "Remove worktree?")
            .size(DialogSize::Small)
            .description(format!(
                "Removes the folder {} and its checkout of {}. Commits on the branch are kept.",
                t.abs_dir,
                t.current_branch.as_deref().unwrap_or("a detached HEAD")
            ))
            .when(dirty, |d| {
                d.child(
                    div()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(c.destructive.background)
                        .text_color(c.destructive.fg)
                        .child(format!(
                            "{} uncommitted {} will be lost.",
                            t.change_count,
                            if t.change_count == 1 {
                                "change"
                            } else {
                                "changes"
                            }
                        )),
                )
            })
            .when_some(self.branch_name().map(str::to_string), |d, branch| {
                d.child(
                    Switch::new(
                        "worktree-delete-branch",
                        format!("Also delete branch {branch}"),
                        self.delete_branch,
                    )
                    .description(if t.merged_to_base {
                        format!("Merged into {}.", t.base_branch)
                    } else {
                        format!(
                            "Not merged into {}; any commits of its own will be lost.",
                            t.base_branch
                        )
                    })
                    .on_toggle(move |on, _, cx| {
                        let _ = toggle.update(cx, |d, cx| {
                            d.delete_branch = on;
                            cx.notify();
                        });
                    }),
                )
            })
            .footer(
                Button::new("worktree-remove-cancel", "Cancel")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                Button::new(
                    "worktree-remove",
                    if dirty {
                        "Discard changes and remove"
                    } else {
                        "Remove worktree"
                    },
                )
                .style(ButtonStyle::Destructive)
                .disabled(self.busy)
                .on_click(move |_, window, cx| {
                    let _ = this.update(cx, |d, cx| d.submit(window, cx));
                }),
            )
    }
}
