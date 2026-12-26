//! The branch section: the selected worktree's remote action and menu in the
//! header, the branch picker and the branch's pull request below. Ports the
//! branch parts of `GitPanel.svelte`.

use gpui::{AnyElement, App, ClickEvent, ClipboardItem, ElementId, SharedString, div};
use nerve_client::contracts::GithubPr;

use super::list::{Target, remote_icon};
use super::remote::{
    Act, Entry, OpState, branch_menu, compare_url, op_icon, op_state, primary_action,
    repository_menu,
};
use super::repos::{Facts, Group, RemoteOp, failure_message, operation_of};
use super::*;
use crate::git_ui::pr_card::PrCard;
use crate::git_ui::{BranchPicker, BranchPickerEvent, PrHead, PrHeads};
use crate::github::filters::repository_key;
use crate::github::watch::Interest;

/// A small icon button for the section header.
fn action_icon(
    id: impl Into<ElementId>,
    icon: Option<IconName>,
    label: impl Into<SharedString>,
    tone: Option<Tone>,
    disabled: bool,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let hover = cx.theme().colors.ghost.hover;
    let label: SharedString = label.into();
    div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(ControlSize::Medium.height())
        .rounded_md()
        .role(gpui::Role::Button)
        .aria_label(label.clone())
        .tooltip(Tooltip::text(label))
        .when(disabled, |el| el.opacity(0.4))
        .when(!disabled, |el| {
            el.cursor_pointer()
                .hover(move |s| s.bg(hover))
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    on_click(window, cx)
                })
        })
        .child(match icon {
            Some(icon) => Icon::new(icon)
                .size(IconSize::Small)
                .color(tone.map_or(TextColor::Muted, TextColor::Status))
                .into_any_element(),
            None => Spinner::new().size(IconSize::Small).into_any_element(),
        })
        .into_any_element()
}

fn to_menu(entries: Vec<Entry>, panel: &WeakEntity<GitPanel>, path: &str) -> Vec<MenuEntry> {
    entries
        .into_iter()
        .map(|entry| match entry {
            Entry::Separator => MenuEntry::Separator,
            Entry::Item {
                act,
                label,
                icon,
                disabled,
                destructive,
            } => {
                let (panel, path) = (panel.clone(), path.to_string());
                let item = MenuEntry::item(label, move |window, cx| {
                    let _ = panel.update(cx, |p, cx| p.do_act(act, &path, window, cx));
                })
                .icon(icon)
                .disabled(disabled);
                if destructive {
                    item.destructive()
                } else {
                    item
                }
            }
        })
        .collect()
}

impl GitPanel {
    // ---------- pull requests ----------

    /// The snapshot keys that can hold `repo`'s PRs: the worktree itself,
    /// then its repository's primary checkout.
    fn pr_keys(&self, repo: &GitRepo, cx: &App) -> Vec<String> {
        let mut keys = vec![repo.relative_path.clone()];
        if let Some(group) = self.group_of(repo, cx) {
            keys.push(group.primary().relative_path.clone());
        }
        keys.dedup();
        keys
    }

    /// The branch's pull request and the snapshot key it came from.
    pub(super) fn pr_of(&self, repo: &GitRepo, cx: &App) -> Option<(String, GithubPr)> {
        let branch = repo.current_branch.as_deref().filter(|_| !repo.detached)?;
        let prs = self.prs.read(cx);
        self.pr_keys(repo, cx)
            .into_iter()
            .find_map(|key| prs.branch_pr(&key, branch).cloned().map(|pr| (key, pr)))
    }

    pub(super) fn repo_url(&self, repo: &GitRepo, cx: &App) -> Option<String> {
        let prs = self.prs.read(cx);
        self.pr_keys(repo, cx)
            .into_iter()
            .find_map(|key| prs.snapshot(&key)?.repository_url.clone())
    }

    pub(super) fn open_pull_request(&mut self, path: &str, number: u64, cx: &mut Context<Self>) {
        let key = self
            .repo(path, cx)
            .and_then(|r| self.pr_of(&r, cx))
            .map_or_else(|| path.to_string(), |(key, _)| key);
        self.hub
            .update(cx, |s, cx| s.open_pull_request(&key, number, cx));
    }

    /// Shows or hides the check runs of the branch's pull request.
    pub(super) fn toggle_checks(&mut self, number: u64, cx: &mut Context<Self>) {
        self.expanded_pr = (self.expanded_pr != Some(number)).then_some(number);
        cx.notify();
    }

    /// Declares what the PR model should watch: every GitHub repository's
    /// list while the panel is shown.
    pub(super) fn sync_interests(&mut self, cx: &mut Context<Self>) {
        let interests: Vec<Interest> = if self.visible {
            self.groups(cx)
                .iter()
                .filter(|g| g.primary().has_github_remote)
                .map(|g| Interest {
                    repo: g.primary().relative_path.clone(),
                    visible: true,
                    list: true,
                    ..Default::default()
                })
                .collect()
        } else {
            Vec::new()
        };
        if interests != self.interests {
            self.interests.clone_from(&interests);
            self.prs
                .update(cx, |m, cx| m.set_interests("git", interests, cx));
        }
    }

    // ---------- the picker ----------

    pub(super) fn ensure_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.selected_repo(cx).map(|r| r.relative_path) else {
            return;
        };
        if self.picker.is_some() {
            return;
        }
        let hub = self.hub.clone();
        let picker = cx.new(|cx| BranchPicker::new(hub, path, window, cx));
        self._picker_subscription = Some(cx.subscribe(&picker, |this, _, event, cx| match event {
            BranchPickerEvent::Failed { title, detail } => {
                this.fail(title.clone(), detail.clone(), cx)
            }
            BranchPickerEvent::RefreshPullRequests => {
                if let Some(repo) = this.selected_repo(cx) {
                    let keys = this.pr_keys(&repo, cx);
                    this.prs.update(cx, |m, cx| {
                        for key in keys {
                            m.refresh(&key, None, cx);
                        }
                    });
                }
            }
            BranchPickerEvent::OpenPullRequest(number) => {
                if let Some(path) = this.selected.clone() {
                    this.open_pull_request(&path, *number, cx);
                }
            }
            BranchPickerEvent::Switched
            | BranchPickerEvent::Created
            | BranchPickerEvent::Deleted => this.fetch(true, cx),
        }));
        self.picker = Some(picker);
        self.sync_picker(cx);
    }

    /// Points the picker at the selection and gives it the PR heads.
    pub(super) fn sync_picker(&mut self, cx: &mut Context<Self>) {
        let (Some(picker), Some(repo)) = (self.picker.clone(), self.selected_repo(cx)) else {
            return;
        };
        let (heads, loading) = {
            let prs = self.prs.read(cx);
            let snapshot = self
                .pr_keys(&repo, cx)
                .into_iter()
                .find_map(|key| prs.snapshot(&key));
            let heads = snapshot.and_then(|s| {
                let (key, _) = repository_key(s.repository_url.as_deref())?;
                Some(PrHeads {
                    repository: key,
                    prs: s
                        .prs
                        .iter()
                        .filter(|pr| pr.state == "OPEN")
                        .map(|pr| PrHead {
                            number: pr.number as u64,
                            head_ref_name: pr.head_ref_name.clone(),
                            head_repository: pr.head_repository.clone(),
                            is_draft: pr.is_draft,
                        })
                        .collect(),
                })
            });
            (heads, snapshot.is_none() && repo.has_github_remote)
        };
        picker.update(cx, |p, cx| {
            p.set_repo(&repo.relative_path, cx);
            p.set_pr_heads(heads, loading, cx);
        });
    }

    // ---------- header ----------

    /// The branch header's remote icon and name.
    pub(super) fn branch_label(&self, repo: &GitRepo) -> AnyElement {
        h_flex()
            .gap_1p5()
            .min_w_0()
            .child(remote_icon(repo, true))
            .child(
                div()
                    .id("branch-repo-name")
                    .min_w_0()
                    .truncate()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .tooltip(Tooltip::text(repo.abs_dir.clone()))
                    .child(repo.name.clone()),
            )
            .into_any_element()
    }

    /// The one contextual remote action, the way back to the base branch (or
    /// out of a merged worktree) and the menu.
    pub(super) fn branch_actions(
        &self,
        repo: &GitRepo,
        group: &Group,
        facts: &Facts,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let this = cx.entity().downgrade();
        let path = repo.relative_path.clone();
        let mut row = h_flex().gap_0p5();
        if repo.has_remote {
            let primary = primary_action(repo);
            let state: OpState = op_state(repo, primary.op, Some(group), facts, &self.cancelling);
            let running = facts.running(repo);
            let failure = facts.failure(repo);
            row = row.child(if let Some(activity) = running {
                let stopping = self.cancelling.contains(&activity.id);
                let can_stop = activity.actions.cancel && !stopping;
                let name = operation_of(activity)
                    .unwrap_or(RemoteOp::Sync)
                    .name()
                    .to_lowercase();
                let (this, id) = (this.clone(), activity.id.clone());
                action_icon(
                    "branch-op-stop",
                    None,
                    if stopping {
                        "Stopping. Waiting for the process to close.".to_string()
                    } else if can_stop {
                        format!("Stop {name}")
                    } else {
                        "Another operation is running in this repository.".to_string()
                    },
                    None,
                    !can_stop,
                    move |_, cx| {
                        let id = id.clone();
                        let _ = this.update(cx, |p, cx| p.cancel_op(id, cx));
                    },
                    cx,
                )
            } else if let Some(activity) = failure {
                let op = operation_of(activity).unwrap_or(RemoteOp::Sync);
                let (this, id) = (this.clone(), activity.id.clone());
                action_icon(
                    "branch-op-retry",
                    Some(IconName::CircleAlert),
                    format!("{} failed: {}. Retry", op.name(), failure_message(activity)),
                    Some(Tone::Destructive),
                    false,
                    move |_, cx| {
                        let id = id.clone();
                        let _ = this.update(cx, |p, cx| p.retry_op(id, cx));
                    },
                    cx,
                )
            } else {
                let (this, repo, op) = (this.clone(), repo.clone(), primary.op);
                let warn = primary.op == RemoteOp::Pull
                    || (primary.op == RemoteOp::Sync
                        && repo.behind.unwrap_or(0) > 0
                        && repo.ahead.unwrap_or(0) > 0);
                action_icon(
                    "branch-op",
                    Some(if primary.label == "Publish branch" {
                        IconName::CloudUpload
                    } else {
                        op_icon(op)
                    }),
                    if state.reason.is_empty() {
                        primary.help.clone()
                    } else {
                        format!("{}. {}", primary.help, state.reason)
                    },
                    warn.then_some(Tone::Warning),
                    state.disabled,
                    move |_, cx| {
                        let repo = repo.clone();
                        let _ = this.update(cx, |p, cx| p.run_op(&repo, op, cx));
                    },
                    cx,
                )
            });
            if !repo.primary_worktree {
                if repo.merged_to_base && !repo.on_base_branch {
                    let (this, path) = (this.clone(), path.clone());
                    row = row.child(action_icon(
                        "branch-merged",
                        Some(IconName::Trash2),
                        format!("Merged into {}. Remove this worktree", repo.base_branch),
                        Some(Tone::Info),
                        false,
                        move |window, cx| {
                            let path = path.clone();
                            let _ = this.update(cx, |p, cx| {
                                p.do_act(Act::RemoveWorktree, &path, window, cx)
                            });
                        },
                        cx,
                    ));
                }
            } else if !repo.on_base_branch {
                row = row.child(self.back_to_base(repo, group, facts, cx));
            }
        }
        let menu_path = path;
        row.child(
            IconButton::new("branch-actions", IconName::Ellipsis, "Branch actions")
                .size(ControlSize::Medium)
                .on_click(move |e: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    let position = e.position();
                    let path = menu_path.clone();
                    let _ = this.update(cx, |p, cx| {
                        p.open_target_menu(Target::Branch(path), position, cx)
                    });
                }),
        )
        .into_any_element()
    }

    /// Switches the primary checkout back to its base branch and pulls. Once
    /// the branch is merged the icon says so.
    fn back_to_base(
        &self,
        repo: &GitRepo,
        group: &Group,
        facts: &Facts,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let op = RemoteOp::SwitchBase;
        let state = op_state(repo, op, Some(group), facts, &self.cancelling);
        let base = &repo.base_branch;
        let mut label = if repo.merged_to_base {
            format!("Merged into {base}. Switch to {base} and pull")
        } else {
            format!("Back to {base}: switch and pull")
        };
        if !state.reason.is_empty() {
            label = format!("{label}. {}", state.reason);
        }
        // While it runs, the remote action beside it shows progress and stops it.
        let disabled = state.disabled || state.activity.is_some();
        let (this, target) = (cx.entity().downgrade(), repo.clone());
        action_icon(
            "branch-back-to-base",
            Some(if repo.merged_to_base {
                IconName::GitMerge
            } else {
                op_icon(op)
            }),
            label,
            repo.merged_to_base.then_some(Tone::Info),
            disabled,
            move |_, cx| {
                let _ = this.update(cx, |p, cx| p.run_op(&target, op, cx));
            },
            cx,
        )
    }

    // ---------- body ----------

    pub(super) fn branch_body(
        &mut self,
        repo: &GitRepo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.ensure_picker(window, cx);
        let pr = self.pr_of(repo, cx);
        v_flex()
            .size_full()
            .gap_1p5()
            .px_2()
            .pb_2()
            .children(self.picker.clone())
            .children(pr.map(|(key, pr)| {
                let number = pr.number as u64;
                let (open, toggle, menu) = (
                    cx.entity().downgrade(),
                    cx.entity().downgrade(),
                    cx.entity().downgrade(),
                );
                let path = repo.relative_path.clone();
                PrCard::new(format!("git-pr-{key}-{number}"), pr)
                    .checked_out(true)
                    .expanded(self.expanded_pr == Some(number))
                    .on_open(move |_, cx| {
                        let path = path.clone();
                        let _ = open.update(cx, |p, cx| p.open_pull_request(&path, number, cx));
                    })
                    .on_toggle_checks(move |_, cx| {
                        let _ = toggle.update(cx, |p, cx| p.toggle_checks(number, cx));
                    })
                    .on_menu(move |position, _, cx| {
                        let _ = menu.update(cx, |p, cx| {
                            let shown = p.expanded_pr == Some(number);
                            p.pr_menu
                                .update(cx, |m, cx| m.show(&key, number, shown, position, cx));
                        });
                    })
            }))
            .into_any_element()
    }

    /// The branch section's natural height, for automatic sizing.
    pub(super) fn branch_content_px(&self, repo: &GitRepo, cx: &App) -> f32 {
        let card = self.pr_of(repo, cx).map_or(0., |_| {
            if self.expanded_pr.is_some() {
                220.
            } else {
                110.
            }
        });
        36. + card + 8.
    }

    // ---------- menus ----------

    /// The open row menu, as entries and where it opens.
    pub(super) fn target_menu(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<(Vec<MenuEntry>, gpui::Point<gpui::Pixels>)> {
        let (target, position) = self.repo_menu.clone()?;
        let facts = self.facts(cx);
        let panel = cx.entity().downgrade();
        let groups = self.groups(cx);
        let entries = match &target {
            Target::Bulk => self.bulk_menu(cx),
            Target::Files(group) => self.phone_group_menu(*group, cx),
            Target::Branch(path) => {
                let repo = self.repo(path, cx)?;
                let group = groups.iter().find(|g| g.key == repo.worktree_group)?;
                let url = self.repo_url(&repo, cx);
                let mut entries = to_menu(
                    branch_menu(&repo, group, &facts, &self.cancelling, url.as_deref()),
                    &panel,
                    path,
                );
                if nerve_ui::phone::touch_sizes() {
                    entries.push(MenuEntry::Separator);
                    entries.extend(self.phone_branch_menu(cx));
                }
                entries
            }
            Target::Group(key) => {
                let group = groups.iter().find(|g| &g.key == key)?;
                let url = self.repo_url(group.primary(), cx);
                let open = self.is_open(key, self.forced_open());
                to_menu(
                    repository_menu(group, open, &facts, &self.cancelling, url.as_deref()),
                    &panel,
                    &group.primary().relative_path,
                )
            }
        };
        Some((entries, position))
    }

    /// Runs a menu action on the worktree at `path`.
    pub(super) fn do_act(
        &mut self,
        act: Act,
        path: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(repo) = self.repo(path, cx) else {
            return;
        };
        let url = self.repo_url(&repo, cx);
        match act {
            Act::Op(op) => self.run_op(&repo, op, cx),
            Act::SwitchBranch => {
                self.select_repo(path, cx);
                self.open_section("branch", cx);
                self.ensure_picker(window, cx);
                if let Some(picker) = self.picker.clone() {
                    picker.update(cx, |p, cx| p.open_dialog(false, window, cx));
                }
            }
            Act::Stashes => self.open_stashes(&repo, window, cx),
            Act::NewWorktree => {
                if let Some(group) = self.group_of(&repo, cx) {
                    self.open_create_worktree(group, window, cx);
                }
            }
            Act::RemoveWorktree => {
                if let Some(project) = self.project.clone() {
                    super::dialogs::WorktreeRemoveDialog::open(
                        self.hub.clone(),
                        project,
                        repo,
                        window,
                        cx,
                    );
                }
            }
            Act::OpenGithub => {
                if let Some(url) = url {
                    crate::markdown::links::open_web(&url, cx);
                }
            }
            Act::CreatePr => {
                if let Some(url) = compare_url(url.as_deref(), &repo) {
                    crate::markdown::links::open_web(&url, cx);
                    if let Some(branch) = &repo.current_branch {
                        self.prs
                            .update(cx, |m, cx| m.expect(&repo.relative_path, branch, cx));
                    }
                }
            }
            Act::CopyUrl => {
                if let Some(url) = url {
                    cx.write_to_clipboard(ClipboardItem::new_string(url));
                }
            }
            Act::ToggleGroup => {
                let key = repo.worktree_group.clone();
                let open = self.is_open(&key, self.forced_open());
                self.toggle_group(&key, !open, cx);
            }
        }
    }

    // ---------- stashes and worktrees ----------

    pub(super) fn open_stashes(
        &mut self,
        repo: &GitRepo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use nerve_client::contracts::GitRepoDetailGetParams;
        use nerve_client::contracts::operations::GitRepoDetailGet;
        let Some(project) = self.project.clone() else {
            return;
        };
        let client = self.hub.read(cx).workbench.clone();
        let hub = self.hub.clone();
        let repo = repo.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = client
                .request::<GitRepoDetailGet>(&GitRepoDetailGetParams {
                    project_id: project.clone(),
                    repo: repo.relative_path.clone(),
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(detail) => super::dialogs::StashDialog::open(
                    hub,
                    project,
                    &repo,
                    detail.stashes,
                    window,
                    cx,
                ),
                Err(e) => this.fail("Could not load stashes", super::ops::message(&e), cx),
            });
        })
        .detach();
    }

    pub(super) fn open_create_worktree(
        &mut self,
        group: Group,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.project.clone() else {
            return;
        };
        let multi = self.groups(cx).len() > 1;
        super::dialogs::WorktreeCreateDialog::open(
            self.hub.clone(),
            project,
            group,
            multi,
            window,
            cx,
        );
    }

    /// The header's all-repositories menu.
    pub(super) fn bulk_menu(&self, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        use super::ops::Bulk;
        let panel = cx.entity().downgrade();
        let item = |label: &str, icon, bulk: Bulk, confirm: bool| {
            let panel = panel.clone();
            MenuEntry::item(label.to_string(), move |window, cx| {
                let _ = panel.update(cx, |p, cx| {
                    if confirm {
                        p.confirm_switch_all(window, cx)
                    } else {
                        p.start_bulk(bulk, cx)
                    }
                });
            })
            .icon(icon)
            .disabled(!self.bulk_enabled(bulk, cx))
        };
        vec![
            MenuEntry::Header("All repositories".into()),
            item("Fetch all", IconName::CloudDownload, Bulk::Fetch, false),
            item("Pull all", IconName::ArrowDown, Bulk::Pull, false),
            item(
                "Back to base",
                IconName::ArrowRightLeft,
                Bulk::SwitchBase,
                true,
            ),
        ]
    }
}
