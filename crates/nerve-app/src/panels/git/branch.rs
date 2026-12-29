//! The selected branch: its pull request's card below the repository list, its
//! branch popover, and what the row menus do. Ports the branch parts of
//! `GitPanel.svelte`.

use gpui::{AnyElement, App, ClipboardItem, canvas, div};
use nerve_client::contracts::GithubPr;

use super::list::Target;
use super::remote::{Act, Entry, branch_menu, compare_url, repository_menu};
use super::repos::Group;
use super::*;
use crate::git_ui::pr_card::PrCard;
use crate::git_ui::{BranchPicker, BranchPickerEvent, PrHead, PrHeads};
use crate::github::filters::repository_key;
use crate::github::watch::Interest;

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
        let prs = self.prs.read(cx);
        self.pr_keys(repo, cx)
            .into_iter()
            .find_map(|key| prs.branch_pr(&key, repo).cloned().map(|pr| (key, pr)))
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
            BranchPickerEvent::PopoverToggled => cx.notify(),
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

    /// The picker, if it is for the worktree at `path`.
    fn picker_of(&self, path: &str) -> Option<&Entity<BranchPicker>> {
        self.picker
            .as_ref()
            .filter(|_| self.selected.as_deref() == Some(path))
    }

    /// The branch popover is open on the row of the worktree at `path`, where
    /// the row's tooltip would cover it.
    pub(super) fn branches_open(&self, path: &str, cx: &App) -> bool {
        self.picker_of(path)
            .is_some_and(|p| p.read(cx).popover().is_some())
    }

    /// `row` with the branch popover of the worktree at `path` anchored to it.
    pub(super) fn with_branches(&self, path: &str, row: AnyElement, cx: &App) -> AnyElement {
        let picker = self.picker_of(path);
        let content = picker.and_then(|p| p.read(cx).popover());
        let picker = picker.map(Entity::downgrade);
        div()
            .flex_none()
            .w_full()
            .min_w_0()
            .child(
                Popover::new(SharedString::from(format!("git-branches-{path}")), row)
                    .placement(PopoverPlacement::BelowStart)
                    .when_some(content, |el, content| el.content(content))
                    .on_dismiss(move |_, cx| {
                        if let Some(picker) = &picker {
                            let _ = picker.update(cx, |p, cx| p.close(cx));
                        }
                    }),
            )
            .into_any_element()
    }

    // ---------- the card ----------

    /// The selected branch's pull request, for below the list. It measures
    /// itself, because the title wraps with the panel's width.
    pub(super) fn selected_pr_card(
        &self,
        repo: &GitRepo,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (key, pr) = self.pr_of(repo, cx)?;
        let number = pr.number as u64;
        let this = cx.entity().downgrade();
        let (open, toggle, menu) = (this.clone(), this.clone(), this.clone());
        let path = repo.relative_path.clone();
        let card = PrCard::new(format!("git-pr-{key}-{number}"), pr)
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
            });
        let measured = self.card_px;
        Some(
            div()
                .relative()
                .flex_none()
                .w_full()
                .px_2()
                .pt_1p5()
                .pb_2()
                .child(card)
                .child(
                    canvas(
                        move |bounds, window, cx| {
                            let height = f32::from(bounds.size.height);
                            if (height - measured).abs() > 0.5 {
                                // gpui draws no frame for a notification sent
                                // while it draws.
                                window.defer(cx, move |_, cx| {
                                    let _ = this.update(cx, |p, cx| {
                                        p.card_px = height;
                                        cx.notify();
                                    });
                                });
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
                )
                .into_any_element(),
        )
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
                let open = self.is_open(key, self.forced_open(cx));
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
                let open = self.is_open(&key, self.forced_open(cx));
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
