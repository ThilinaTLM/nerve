//! The full branch dialog: switch between branches (search, scope, delete,
//! pull request badges) or create one. Ports `GitBranchDialog.svelte` and
//! `GitBranchRow.svelte`.

use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, ScrollHandle, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Window, div, prelude::FluentBuilder, rems,
};
use nerve_ui::components::{DialogShell, DialogSize, ModalLayer, ModalOptions};
use nerve_ui::prelude::*;
use nerve_ui::text_area::TextArea;

use super::branch_model::{
    BranchGroups, BranchRow, GitBranch, can_delete_branch, group_branches, is_plausible_branch_name,
};
use super::branches::{Branches, BranchesEvent};
use crate::relative_time::now_ms;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogView {
    Switch,
    Create,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    Local,
    Remote,
    All,
}

impl Scope {
    fn id(self) -> &'static str {
        match self {
            Scope::Local => "local",
            Scope::Remote => "remote",
            Scope::All => "all",
        }
    }

    fn from_id(id: &str) -> Self {
        match id {
            "remote" => Scope::Remote,
            "all" => Scope::All,
            _ => Scope::Local,
        }
    }
}

pub struct BranchDialog {
    focus: FocusHandle,
    branches: Entity<Branches>,
    view: DialogView,
    scope: Scope,
    filter: Entity<TextArea>,
    name: Entity<TextArea>,
    delete_candidate: Option<GitBranch>,
    /// Focus the view's input on the next render (the dialog was just
    /// opened or switched views).
    focus_input: bool,
    list_scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl BranchDialog {
    /// Opens the dialog for `branches`' repository.
    pub fn open(branches: Entity<Branches>, view: DialogView, window: &mut Window, cx: &mut App) {
        let dialog = cx.new(|cx| Self::new(branches, view, window, cx));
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

    fn new(
        branches: Entity<Branches>,
        view: DialogView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let filter = cx.new(|cx| {
            TextArea::new(cx)
                .placeholder("Search branches or PRs")
                .single_line(true)
        });
        let name = cx.new(|cx| {
            TextArea::new(cx)
                .placeholder("feat/my-change")
                .single_line(true)
        });
        let subscriptions = vec![
            cx.observe(&branches, |_, _, cx| cx.notify()),
            cx.observe(&filter, |_, _, cx| cx.notify()),
            cx.observe(&name, |_, _, cx| cx.notify()),
            cx.subscribe_in(&name, window, |this, _, event, _, cx| {
                if matches!(event, nerve_ui::TextAreaEvent::Submit) {
                    this.create(cx);
                }
            }),
            // A switch or create ends the dialog; a delete keeps it open.
            cx.subscribe_in(&branches, window, |_, _, event, window, cx| match event {
                BranchesEvent::Switched | BranchesEvent::Created => ModalLayer::close(window, cx),
                _ => {}
            }),
        ];
        branches.update(cx, |b, cx| b.refresh(cx));
        Self {
            focus: cx.focus_handle(),
            branches,
            view,
            scope: Scope::Local,
            filter,
            name,
            delete_candidate: None,
            focus_input: true,
            list_scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        }
    }

    fn set_view(&mut self, view: DialogView, cx: &mut Context<Self>) {
        self.view = view;
        self.focus_input = true;
        cx.notify();
    }

    fn name_text(&self, cx: &App) -> String {
        self.name.read(cx).text().to_string()
    }

    fn create(&mut self, cx: &mut Context<Self>) {
        let name = self.name_text(cx);
        let b = self.branches.read(cx);
        if is_plausible_branch_name(&name) && !b.creating() {
            let name = name.trim().to_string();
            self.branches.update(cx, |b, cx| b.create(&name, cx));
        }
    }

    fn groups(&self, base: Option<&str>, cx: &App) -> BranchGroups {
        let b = self.branches.read(cx);
        group_branches(
            b.branches(),
            self.filter.read(cx).text(),
            base,
            b.pr_heads(),
            now_ms(),
        )
    }
}

impl Focusable for BranchDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for BranchDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        if std::mem::take(&mut self.focus_input) {
            let input = match self.view {
                DialogView::Switch => &self.filter,
                DialogView::Create => &self.name,
            };
            window.focus(&input.focus_handle(cx), cx);
        }
        if let Some(branch) = self.delete_candidate.clone() {
            return self.render_delete(branch, cx).into_any_element();
        }
        match self.view {
            DialogView::Switch => self.render_switch(cx).into_any_element(),
            DialogView::Create => self.render_create(cx).into_any_element(),
        }
    }
}

impl BranchDialog {
    fn current_label(repo: &crate::git::GitRepo) -> String {
        repo.current_branch
            .clone()
            .unwrap_or_else(|| "detached".to_string())
    }

    fn render_delete(&self, branch: GitBranch, cx: &mut Context<Self>) -> DialogShell {
        let this = cx.entity().downgrade();
        let branches = self.branches.clone();
        let target = branch.clone();
        DialogShell::new("branch-delete-dialog", &self.focus, "Delete local branch?")
            .size(DialogSize::Confirm)
            .description(format!(
                "Delete “{}”? Git will only delete it if it is fully merged.",
                branch.name
            ))
            .footer(
                Button::new("branch-delete-cancel", "Cancel")
                    .style(ButtonStyle::Outlined)
                    .on_click({
                        let this = this.clone();
                        move |_, _, cx| {
                            let _ = this.update(cx, |d, cx| {
                                d.delete_candidate = None;
                                cx.notify();
                            });
                        }
                    }),
            )
            .footer(
                Button::new("branch-delete-confirm", "Delete branch")
                    .style(ButtonStyle::Destructive)
                    .on_click(move |_, _, cx| {
                        let _ = this.update(cx, |d, cx| {
                            d.delete_candidate = None;
                            cx.notify();
                        });
                        branches.update(cx, |b, cx| b.delete(&target, cx));
                    }),
            )
    }

    fn render_create(&self, cx: &mut Context<Self>) -> DialogShell {
        let b = self.branches.read(cx);
        let context = b.context(cx);
        let creating = b.creating();
        let enabled = context.is_some();
        let current = context
            .as_ref()
            .map(|(repo, _)| Self::current_label(repo))
            .unwrap_or_default();
        let description = context
            .as_ref()
            .map(|(repo, _)| format!("{} · on {}", repo.name, Self::current_label(repo)));
        let name = self.name_text(cx);
        let trimmed = name.trim();
        let valid = is_plausible_branch_name(&name);
        let invalid = !trimmed.is_empty() && !valid;
        let this = cx.entity().downgrade();
        let mut input = TextInput::new(&self.name).label("Branch name").error(
            invalid.then_some("Enter a valid branch name (no spaces or special characters)."),
        );
        if !invalid {
            input = input.hint(format!("Starts from {current} and switches to it."));
        }
        DialogShell::new("branch-dialog", &self.focus, "New branch")
            .size(DialogSize::Medium)
            .when_some(description, |d, text| d.description(text))
            .child(input)
            .footer(Button::new("branch-create-cancel", "Cancel").on_click({
                let this = this.clone();
                move |_, _, cx| {
                    let _ = this.update(cx, |d, cx| d.set_view(DialogView::Switch, cx));
                }
            }))
            .footer(
                Button::new("branch-create", "Create and switch")
                    .style(ButtonStyle::Solid)
                    .disabled(!enabled || creating || !valid)
                    .on_click(move |_, _, cx| {
                        let _ = this.update(cx, |d, cx| d.create(cx));
                    }),
            )
    }

    fn render_switch(&self, cx: &mut Context<Self>) -> DialogShell {
        let c = cx.theme().colors.clone();
        let b = self.branches.read(cx);
        let context = b.context(cx);
        let enabled = context.is_some();
        let base = context.as_ref().map(|(r, _)| r.base_branch.clone());
        let checked_out = context.as_ref().map(|(_, m)| m.clone()).unwrap_or_default();
        let loading = b.loading();
        let loading_prs = b.loading_pr_heads();
        let switching = b.switching().map(str::to_string);
        let deleting = b.deleting().map(str::to_string);
        let groups = self.groups(base.as_deref(), cx);
        let visible: &[BranchRow] = match self.scope {
            Scope::Local => &groups.local,
            Scope::Remote => &groups.remote,
            Scope::All => &groups.all,
        };
        let shown = [
            (
                "Current",
                visible
                    .iter()
                    .filter(|r| r.branch.current)
                    .collect::<Vec<_>>(),
            ),
            (
                "Local",
                visible
                    .iter()
                    .filter(|r| !r.branch.current && !r.branch.remote)
                    .collect(),
            ),
            (
                "Remote",
                visible.iter().filter(|r| r.branch.remote).collect(),
            ),
        ];
        let filter = self.filter.read(cx).text().trim().to_string();
        let this = cx.entity().downgrade();

        let mut list = div()
            .id("branch-dialog-list")
            .role(gpui::Role::List)
            .aria_label("Branches")
            .v_flex()
            .max_h(rems(28.))
            .min_h(rems(12.))
            .overflow_y_scroll()
            .track_scroll(&self.list_scroll)
            .rounded(nerve_ui::style::radius::MD)
            .bg(c.surface.well)
            .p_1p5();
        if loading && visible.is_empty() {
            list = list.child(
                h_flex()
                    .justify_center()
                    .gap_2()
                    .px_3()
                    .py(rems(2.5))
                    .text_color(c.text.muted)
                    .child(Spinner::new())
                    .child("Loading branches…"),
            );
        } else if visible.is_empty() {
            list = list.child(
                div()
                    .py_8()
                    .flex()
                    .justify_center()
                    .text_color(c.text.muted)
                    .child(if filter.is_empty() {
                        "No branches found".to_string()
                    } else {
                        format!("No branches match “{filter}”")
                    }),
            );
        } else {
            for (label, rows) in shown.iter().filter(|(_, rows)| !rows.is_empty()) {
                let mut group = GroupLabel::new(*label);
                if *label != "Current" {
                    group = group.count(rows.len());
                }
                list = list.child(group);
                for row in rows {
                    list = list.child(self.render_row(
                        row,
                        base.as_deref(),
                        enabled,
                        switching.as_deref() == Some(row.branch.name.as_str()),
                        deleting.as_deref() == Some(row.branch.name.as_str()),
                        checked_out.get(&row.branch.name).cloned(),
                        cx,
                    ));
                }
            }
        }

        let counts = [
            (Scope::Local, "Local", groups.local.len()),
            (Scope::Remote, "Remote", groups.remote.len()),
            (Scope::All, "All", groups.all.len()),
        ];
        let scope = SegmentedControl::new("branch-scope", "Branch scope")
            .options(
                counts
                    .iter()
                    .map(|(s, label, n)| SegmentOption::new(s.id(), format!("{label} {n}"))),
            )
            .selected(Some(self.scope.id()))
            .on_select({
                let this = this.clone();
                move |id, _, cx| {
                    let scope = Scope::from_id(id);
                    let _ = this.update(cx, |d, cx| {
                        d.scope = scope;
                        cx.notify();
                    });
                }
            });
        let description = context
            .as_ref()
            .map(|(repo, _)| format!("{} · on {}", repo.name, Self::current_label(repo)));
        let list = div().relative().child(list).child(Scrollbar::new(
            "branch-dialog-scrollbar",
            self.list_scroll.clone(),
        ));
        DialogShell::new("branch-dialog", &self.focus, "Branches")
            .size(DialogSize::Medium)
            .when_some(description, |d, text| d.description(text))
            .header_action(
                IconButton::new("branch-refresh", IconName::RefreshCw, "Refresh branches")
                    .size(ControlSize::Small)
                    .disabled(loading)
                    .on_click({
                        let branches = self.branches.clone();
                        move |_, _, cx| branches.update(cx, |b, cx| b.refresh(cx))
                    }),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(SearchField::new(&self.filter)),
                    )
                    .when(loading_prs && !loading, |el| el.child(Spinner::new()))
                    .child(scope),
            )
            .child(list)
            .footer(div().flex_1().text_color(c.text.muted).child(format!(
                "{} of {} {}",
                visible.len(),
                groups.all.len(),
                if groups.all.len() == 1 {
                    "branch"
                } else {
                    "branches"
                }
            )))
            .footer(
                Button::new("branch-new", "New branch")
                    .icon(IconName::Plus)
                    .style(ButtonStyle::Outlined)
                    .disabled(!enabled)
                    .on_click(move |_, _, cx| {
                        let _ = this.update(cx, |d, cx| d.set_view(DialogView::Create, cx));
                    }),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn render_row(
        &self,
        row: &BranchRow,
        base: Option<&str>,
        enabled: bool,
        switching: bool,
        deleting: bool,
        elsewhere: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = cx.theme().colors.clone();
        let branch = row.branch.clone();
        let name = branch.name.clone();
        let is_base = base.is_some_and(|b| row.is_base(b));
        let elsewhere = elsewhere.filter(|_| !branch.remote);
        let can_delete = enabled && elsewhere.is_none() && can_delete_branch(&branch, base);
        let busy = switching || deleting;
        let show_actions = !branch.current && !busy && elsewhere.is_none();
        let label = match (&elsewhere, branch.current) {
            (_, true) => format!("{name}, current branch"),
            (Some(folder), _) => format!("{name}, checked out in {folder}"),
            _ => format!("Switch to {name}"),
        };
        let branches = self.branches.clone();
        let this = cx.entity().downgrade();

        let lead = if switching {
            Spinner::new().size(IconSize::Small).into_any_element()
        } else if branch.current {
            Icon::new(IconName::Check)
                .size(IconSize::Small)
                .color(TextColor::Accent)
                .into_any_element()
        } else {
            Icon::new(IconName::GitBranch)
                .size(IconSize::Small)
                .color(TextColor::Muted)
                .into_any_element()
        };
        let main = ButtonLike::new(SharedString::from(format!("branch-row-{name}")), label)
            .size(ControlSize::Large)
            .full_width()
            .selected(branch.current)
            .disabled(!enabled || branch.current || busy || elsewhere.is_some())
            .on_click({
                let branches = branches.clone();
                let branch = branch.clone();
                move |_, _, cx| branches.update(cx, |b, cx| b.switch(&branch, cx))
            })
            .child(lead)
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(name.clone()),
            )
            .when(is_base, |el| el.child(Badge::new("base").tone(Tone::Info)));

        let time = match &elsewhere {
            Some(folder) => format!("in {folder}"),
            None => row.updated_label(),
        };
        h_flex()
            .h(rems(2.))
            .min_w_0()
            .gap_2()
            .child(div().flex_1().min_w_0().child(main))
            .when_some(row.pull_request.clone(), |el, pr| {
                let number = pr.number;
                let label = if pr.is_draft {
                    format!("#{number} draft")
                } else {
                    format!("#{number}")
                };
                el.child(Badge::new(label).tone(Tone::Brand).on_click(
                    SharedString::from(format!("branch-pr-{name}")),
                    {
                        let branches = branches.clone();
                        move |_, window, cx| {
                            ModalLayer::close(window, cx);
                            branches.update(cx, |b, cx| b.open_pull_request(number, cx));
                        }
                    },
                ))
            })
            .child(
                h_flex()
                    .flex_none()
                    .justify_end()
                    .gap_1()
                    .text_color(c.text.muted)
                    .when(deleting, |el| el.child(Spinner::new()))
                    .when(!deleting, |el| el.child(time))
                    .when(show_actions, |el| {
                        el.child(
                            Button::new(
                                SharedString::from(format!("branch-switch-{name}")),
                                "Switch",
                            )
                            .style(ButtonStyle::Outlined)
                            .size(ControlSize::Small)
                            .disabled(!enabled)
                            .on_click({
                                let branches = branches.clone();
                                let branch = branch.clone();
                                move |_, _, cx| branches.update(cx, |b, cx| b.switch(&branch, cx))
                            }),
                        )
                        .when(can_delete, |el| {
                            el.child(
                                IconButton::new(
                                    SharedString::from(format!("branch-delete-{name}")),
                                    IconName::Trash2,
                                    "Delete branch",
                                )
                                .size(ControlSize::Small)
                                .on_click({
                                    let branch = branch.clone();
                                    move |_, _, cx| {
                                        let _ = this.update(cx, |d, cx| {
                                            d.delete_candidate = Some(branch.clone());
                                            cx.notify();
                                        });
                                    }
                                }),
                            )
                        })
                    }),
            )
            .into_any_element()
    }
}
