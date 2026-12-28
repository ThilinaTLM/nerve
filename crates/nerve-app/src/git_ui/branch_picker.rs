//! `BranchPicker`: the branches of the Git panel's selected worktree, as a
//! popover (search, Local and Remote groups, switch) whose footer opens the
//! full dialog. The desktop panel anchors the popover to the worktree's row;
//! rendered as a view, as on the phone, it is a trigger with the branch's
//! name. Ports `GitBranchSelector.svelte` and `GitBranchPopover.svelte`.
//!
//! ```ignore
//! let picker = cx.new(|cx| BranchPicker::new(hub.clone(), ".".into(), window, cx));
//! cx.subscribe(&picker, |this, _, event: &BranchPickerEvent, cx| match event {
//!     BranchPickerEvent::OpenPullRequest(number) => this.open_pull_request(*number, cx),
//!     BranchPickerEvent::RefreshPullRequests => this.reload_pull_requests(cx),
//!     BranchPickerEvent::Failed { title, detail } => this.report(title, detail, cx),
//!     _ => {}
//! });
//! // Double-click on the branch row: picker.update(cx, |p, cx| p.open_popover(window, cx));
//! // Context menu "Switch branch…": picker.update(cx, |p, cx| p.open_dialog(false, window, cx));
//! ```

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AppContext, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder, rems,
};
use nerve_ui::components::{PickerEvent, PickerItem, PickerMode, PickerSection};
use nerve_ui::phone::{TOUCH_TARGET, touch_sizes};
use nerve_ui::prelude::*;

use super::branch_dialog::{BranchDialog, DialogView};
use super::branch_model::{BranchRow, PrHeads, group_branches};
use super::branches::{Branches, BranchesEvent};
use crate::hub::Hub;
use crate::relative_time::now_ms;

/// What the owner reacts to. Switching, creating and deleting also reach the
/// shared git snapshot through the workspace watch.
pub enum BranchPickerEvent {
    Switched,
    Created,
    Deleted,
    /// An operation failed; show it with the app's notifications.
    Failed {
        title: String,
        detail: String,
    },
    /// Reload the pull request heads (the branch badges).
    RefreshPullRequests,
    /// A pull request badge was chosen in the dialog.
    OpenPullRequest(u64),
    /// The popover opened or closed: whoever shows [`BranchPicker::popover`]
    /// renders again.
    PopoverToggled,
}

impl EventEmitter<BranchPickerEvent> for BranchPicker {}

pub struct BranchPicker {
    hub: Entity<Hub>,
    branches: Entity<Branches>,
    picker: Entity<Picker>,
    repo_ref: String,
    open: bool,
    /// The popover search text, for the empty message.
    query: String,
    /// Whether branch operations are available (the footer buttons read it).
    enabled: Rc<Cell<bool>>,
    _subscriptions: Vec<Subscription>,
}

impl BranchPicker {
    /// A picker for the repository at `repo_ref` (its path relative to the
    /// project, `.` for the project root) of the selected project.
    pub fn new(
        hub: Entity<Hub>,
        repo_ref: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (git, project_id) = {
            let s = hub.read(cx);
            (
                s.git.clone(),
                s.selected_project(cx)
                    .map(str::to_string)
                    .unwrap_or_default(),
            )
        };
        let branches =
            cx.new(|_| Branches::new(hub.clone(), git.clone(), project_id, repo_ref.clone()));
        let enabled = Rc::new(Cell::new(true));
        let this = cx.entity().downgrade();
        let picker = cx.new(|cx| {
            Picker::new("branch-picker", PickerMode::Single, window, cx)
                .title("Branches")
                .show_count(true)
                .searchable("Search branches", window, cx)
                .virtualized(true)
                .empty_text("No branches yet.")
                .footer({
                    let enabled = enabled.clone();
                    move |_, _| {
                        let enabled = enabled.get();
                        let button = |id: &'static str, label: &'static str, icon, new: bool| {
                            let this = this.clone();
                            div().flex_1().min_w_0().child(
                                Button::new(id, label)
                                    .icon(icon)
                                    .size(ControlSize::Small)
                                    .disabled(!enabled)
                                    .on_click(move |_, window, cx| {
                                        let _ = this.update(cx, |p, cx| {
                                            p.open_dialog(new, window, cx);
                                        });
                                    }),
                            )
                        };
                        h_flex()
                            .gap_1()
                            .child(button(
                                "branch-new-popover",
                                "New branch",
                                IconName::Plus,
                                true,
                            ))
                            .child(button(
                                "branch-all",
                                "All branches",
                                IconName::Settings2,
                                false,
                            ))
                            .into_any_element()
                    }
                })
        });
        let subscriptions = vec![
            cx.observe(&branches, |this, _, cx| this.sync(cx)),
            cx.observe(&git, |this, _, cx| this.sync(cx)),
            cx.subscribe(&branches, |_, _, event, cx| {
                cx.emit(match event {
                    BranchesEvent::Switched => BranchPickerEvent::Switched,
                    BranchesEvent::Created => BranchPickerEvent::Created,
                    BranchesEvent::Deleted => BranchPickerEvent::Deleted,
                    BranchesEvent::Failed { title, detail } => BranchPickerEvent::Failed {
                        title: title.clone(),
                        detail: detail.clone(),
                    },
                    BranchesEvent::RefreshPullRequests => BranchPickerEvent::RefreshPullRequests,
                    BranchesEvent::OpenPullRequest(n) => BranchPickerEvent::OpenPullRequest(*n),
                })
            }),
            cx.subscribe(&picker, |this, _, event, cx| match event {
                PickerEvent::Confirm(name) => this.choose(name, cx),
                PickerEvent::Dismiss => this.close(cx),
                PickerEvent::QueryChanged(query) => {
                    this.query.clone_from(query);
                    this.sync(cx);
                }
                _ => {}
            }),
        ];
        let mut this = Self {
            hub,
            branches,
            picker,
            repo_ref,
            open: false,
            query: String::new(),
            enabled,
            _subscriptions: subscriptions,
        };
        this.sync(cx);
        this
    }

    /// The open pull requests (from the PR snapshot) for the branch badges.
    pub fn set_pr_heads(&mut self, heads: Option<PrHeads>, loading: bool, cx: &mut Context<Self>) {
        self.branches
            .update(cx, |b, cx| b.set_pr_heads(heads, loading, cx));
    }

    /// Points the picker at another worktree (or project).
    pub fn set_repo(&mut self, repo_ref: &str, cx: &mut Context<Self>) {
        let project = self
            .hub
            .read(cx)
            .selected_project(cx)
            .map(str::to_string)
            .unwrap_or_default();
        self.repo_ref = repo_ref.to_string();
        self.branches
            .update(cx, |b, cx| b.set_target(&project, repo_ref, cx));
        self.sync(cx);
    }

    /// The popover's content while it is open, for an owner that anchors it
    /// to an element of its own.
    pub fn popover(&self) -> Option<Entity<Picker>> {
        self.open.then(|| self.picker.clone())
    }

    /// Opens the branch popover (double-click on the branch row).
    pub fn open_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.enabled.get() && !self.open {
            self.toggle(window, cx);
        }
    }

    /// Opens the full dialog, on the create view when `create`.
    pub fn open_dialog(&mut self, create: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.close(cx);
        if !self.enabled.get() {
            return;
        }
        let view = if create {
            DialogView::Create
        } else {
            DialogView::Switch
        };
        BranchDialog::open(self.branches.clone(), view, window, cx);
    }

    fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = !self.open;
        if self.open {
            self.query.clear();
            self.branches.update(cx, |b, cx| {
                b.ensure_loaded(cx);
                cx.emit(BranchesEvent::RefreshPullRequests);
            });
            self.picker.update(cx, |p, cx| p.reset(cx));
            self.sync(cx);
            self.picker.update(cx, |p, cx| p.focus(window, cx));
        }
        cx.emit(BranchPickerEvent::PopoverToggled);
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if self.open {
            self.open = false;
            cx.emit(BranchPickerEvent::PopoverToggled);
            cx.notify();
        }
    }

    fn choose(&mut self, name: &str, cx: &mut Context<Self>) {
        let branch = self
            .branches
            .read(cx)
            .branches()
            .iter()
            .find(|b| b.name == name)
            .cloned();
        if let Some(branch) = branch {
            self.branches.update(cx, |b, cx| b.switch(&branch, cx));
        }
    }

    /// Rebuilds the popover rows from the model and the git snapshot.
    fn sync(&mut self, cx: &mut Context<Self>) {
        let enabled = self.enabled.get();
        let b = self.branches.read(cx);
        let (base, checked_out) = match b.context(cx) {
            Some((repo, map)) => (Some(repo.base_branch), map),
            None => (None, Default::default()),
        };
        let rows = group_branches(b.branches(), "", base.as_deref(), b.pr_heads(), now_ms()).all;
        let switching = b.switching().map(str::to_string);
        let empty = if b.loading() {
            "Loading branches…"
        } else if !self.query.trim().is_empty() {
            "No branches match your search."
        } else {
            "No branches yet."
        };
        let item = |row: &BranchRow| {
            let branch = &row.branch;
            let elsewhere = (!branch.remote)
                .then(|| checked_out.get(&branch.name))
                .flatten();
            let is_base = base.as_deref().is_some_and(|b| row.is_base(b));
            let mut keywords = vec![
                branch.upstream.clone().unwrap_or_default(),
                row.pull_request
                    .as_ref()
                    .map(|pr| format!("#{}", pr.number))
                    .unwrap_or_default(),
                if branch.current { "current" } else { "" }.to_string(),
                if is_base { "base" } else { "" }.to_string(),
                if branch.remote { "remote" } else { "local" }.to_string(),
            ];
            keywords.retain(|k| !k.is_empty());
            let mut item = PickerItem::new(branch.name.clone(), branch.name.clone())
                .icon(IconName::GitBranch)
                .busy(switching.as_deref() == Some(branch.name.as_str()))
                .checked(branch.current)
                .trailing(match elsewhere {
                    Some(folder) => format!("in {folder}"),
                    None => row.updated_label().replacen("Updated ", "", 1),
                });
            if is_base && !branch.current {
                item = item.tag("base", Tone::Info);
            }
            item.disabled =
                !enabled || branch.current || switching.is_some() || elsewhere.is_some();
            item.keywords = keywords.into_iter().map(SharedString::from).collect();
            item
        };
        let local: Vec<PickerItem> = rows
            .iter()
            .filter(|r| !r.branch.remote)
            .map(&item)
            .collect();
        let remote: Vec<PickerItem> = rows.iter().filter(|r| r.branch.remote).map(&item).collect();
        let sections = [("Local", local), ("Remote", remote)]
            .into_iter()
            .filter(|(_, items)| !items.is_empty())
            .map(|(title, items)| PickerSection::new(Some(title), items))
            .collect();
        self.picker.update(cx, |p, cx| {
            p.set_empty_text(empty);
            p.set_sections(sections, cx);
        });
        cx.notify();
    }
}

impl Render for BranchPicker {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        let repo = self.branches.read(cx).context(cx).map(|(repo, _)| repo);
        let current = repo.as_ref().and_then(|r| r.current_branch.clone());
        let title = format!(
            "{}: switch branch in {}",
            current.as_deref().unwrap_or("detached"),
            repo.as_ref()
                .map(super::branch_model::repo_path_label)
                .unwrap_or_default()
        );
        let enabled = self.enabled.get();
        let label = match &current {
            Some(name) => div()
                .flex_1()
                .min_w_0()
                .whitespace_nowrap()
                .text_ellipsis_middle()
                .overflow_hidden()
                .child(name.to_string())
                .into_any_element(),
            None => div()
                .flex_1()
                .min_w_0()
                .whitespace_nowrap()
                .text_ellipsis()
                .overflow_hidden()
                .text_color(cx.theme().status(Tone::Warning).fg)
                .child("detached")
                .into_any_element(),
        };
        let hover = c.ghost.hover;
        let trigger = h_flex()
            .id("branch-picker-trigger")
            .role(gpui::Role::Button)
            .aria_label(SharedString::from(title))
            .w_full()
            .min_w_0()
            .gap_1p5()
            .px(rems(0.125))
            .rounded(nerve_ui::style::radius::SM)
            .text_role(TextRole::Ui)
            .when(touch_sizes(), |el| el.min_h(TOUCH_TARGET))
            .when(enabled, |el| {
                el.cursor_pointer()
                    .hover(move |st| st.bg(hover))
                    .on_click(cx.listener(|this, _, window, cx| this.toggle(window, cx)))
            })
            .when(!enabled, |el| el.opacity(0.5))
            .child(
                Icon::new(IconName::GitBranch)
                    .size(IconSize::Small)
                    .color(TextColor::Muted),
            )
            .child(label)
            .child(
                Icon::new(IconName::ChevronDown)
                    .size(IconSize::XSmall)
                    .color(TextColor::Muted),
            );
        let this = cx.entity().downgrade();
        div().w_full().min_w_0().child(
            Popover::new("branch-picker-popover", trigger)
                .placement(PopoverPlacement::BelowStart)
                .when(self.open, |p| p.content(self.picker.clone()))
                .on_dismiss(move |_, cx| {
                    let _ = this.update(cx, |p, cx| p.close(cx));
                }),
        )
    }
}
