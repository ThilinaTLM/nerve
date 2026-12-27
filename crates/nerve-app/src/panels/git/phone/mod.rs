//! The Changes page of the phone layout: one list with the branch, its pull
//! request and the changed files, and the commit button below it. It shows
//! the desktop panel's state and runs its actions; what it says is decided in
//! [`rows`].

mod rows;

use gpui::{
    AnyElement, FontWeight, ListAlignment, ListState, Role, Stateful, div, list, px, relative,
};
use nerve_client::contracts::{GithubChecksSummaryStatus, GithubPr};
use nerve_ui::components::{DiffStat, Picker, PickerEvent, PickerItem, PickerMode, PickerSection};
use nerve_ui::phone::TOUCH_TARGET;
use nerve_ui::style::radius;

pub(super) use self::rows::Group as FileGroup;
use self::rows::{Commit, Row};
use super::list::Target;
use super::remote::{op_icon, op_state, plural};
use super::repos::{
    RemoteOp, SyncKind, failure_message, needs_attention, operation_of, sync_state,
};
use super::*;
use crate::git_ui::branch_model::worktree_folder;
use crate::git_ui::pr_card::{checks_tone, run_glyph, state_glyph};
use crate::github::checks::{Group as CheckGroup, by_group, unfinished};
use crate::relative_time::{RelativeStyle, now_ms, relative_time_label};

/// The list is this much longer than the screen in each direction.
const OVERDRAW: Pixels = px(300.);
/// Searching pays off from this many repositories and worktrees on.
const SEARCH_FROM: usize = 8;

pub(super) struct PhoneChanges {
    rows: Vec<Row>,
    list: ListState,
    /// The worktree `rows` are of.
    shown: Option<String>,
    /// The changes differ from `rows`.
    stale: bool,
    /// The repository sheet, while it is open.
    repos: Option<(Entity<Picker>, Subscription)>,
}

impl Default for PhoneChanges {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            list: ListState::new(0, ListAlignment::Top, OVERDRAW),
            shown: None,
            stale: true,
            repos: None,
        }
    }
}

impl PhoneChanges {
    pub fn invalidate(&mut self) {
        self.stale = true;
    }
}

fn card(id: impl Into<ElementId>, cx: &App) -> Stateful<gpui::Div> {
    let c = &cx.theme().colors;
    v_flex()
        .id(id)
        .w_full()
        .min_w_0()
        .rounded(radius::LG)
        .bg(c.surface.card)
        .border_1()
        .border_color(c.border.variant)
}

impl GitPanel {
    pub(super) fn phone_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if let Some(instead) = self.no_repositories(cx) {
            return v_flex().size_full().child(instead).into_any_element();
        }
        self.phone_sync_rows();
        self.ensure_picker(window, cx);
        let render = cx.processor(|this, ix: usize, _, cx| this.phone_row(ix, cx));
        let commit = self
            .loaded
            .then(|| self.selected_repo(cx))
            .flatten()
            .and_then(|repo| rows::commit(&repo, &self.selected_changes()));
        v_flex()
            .size_full()
            .child(
                list(self.phone.list.clone(), render)
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .pb_4(),
            )
            .children(commit.map(|commit| self.phone_commit_bar(commit, cx)))
            .into_any_element()
    }

    fn phone_sync_rows(&mut self) {
        if !std::mem::take(&mut self.phone.stale) {
            return;
        }
        let new = rows::rows(
            self.loaded,
            self.load_error.as_deref(),
            &self.selected_changes(),
        );
        if self.phone.shown == self.selected {
            let (range, count) = rows::changed_range(&self.phone.rows, &new);
            self.phone.list.splice(range, count);
        } else {
            self.phone.shown.clone_from(&self.selected);
            self.phone.list.reset(new.len());
        }
        self.phone.rows = new;
    }

    fn phone_row(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        match self.phone.rows.get(ix).cloned() {
            Some(Row::Head) => self.phone_head(cx),
            Some(Row::Loading) => h_flex()
                .py_8()
                .justify_center()
                .gap_2()
                .child(Spinner::new())
                .child(Label::new("Loading changes\u{2026}").color(TextColor::Muted))
                .into_any_element(),
            Some(Row::Failed(error)) => Self::load_failed(&error, cx).card().into_any_element(),
            Some(Row::Clean) => clean(cx),
            Some(Row::Group {
                group,
                title,
                count,
            }) => self.phone_group(group, title, count, cx),
            Some(Row::File(group, key)) => self.phone_file(group, key, cx),
            None => div().into_any_element(),
        }
    }

    // ---------- branch and pull request ----------

    fn phone_head(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(repo) = self.selected_repo(cx) else {
            return div().into_any_element();
        };
        let repos = self.repos(cx);
        let facts = self.facts(cx);
        v_flex()
            .w_full()
            .px_2()
            .pt_1()
            .pb_2()
            .gap_2()
            .when(repos.len() > 1, |el| {
                el.child(self.phone_repo_switch(&repo, &repos, cx))
            })
            .children(facts.read_error(&repo).map(|error| {
                Callout::new(
                    "git-phone-read-error",
                    Tone::Warning,
                    "Could not read this repository",
                )
                .icon(IconName::TriangleAlert)
                .text(format!("Showing its last known state. {}", error.message))
            }))
            .child(self.phone_branch(&repo, &facts, cx))
            .children(
                self.pr_of(&repo, cx)
                    .map(|(key, pr)| self.phone_pr(&repo, key, &pr, cx)),
            )
            .into_any_element()
    }

    fn phone_branch(&self, repo: &GitRepo, facts: &Facts, cx: &mut Context<Self>) -> AnyElement {
        let state = sync_state(repo, facts);
        let (line, color) = match (facts.running(repo), facts.failure(repo)) {
            (Some(activity), _) => (
                format!(
                    "{} is running",
                    operation_of(activity).unwrap_or(RemoteOp::Sync).name()
                ),
                TextColor::Muted,
            ),
            (None, Some(activity)) => (
                format!(
                    "{} failed: {}",
                    operation_of(activity).unwrap_or(RemoteOp::Sync).name(),
                    failure_message(activity)
                ),
                Tone::Destructive.into(),
            ),
            (None, None) => (
                rows::sync_line(repo),
                match state.kind {
                    SyncKind::Behind | SyncKind::Diverged => Tone::Warning.into(),
                    _ => TextColor::Muted,
                },
            ),
        };
        let path = repo.relative_path.clone();
        card("git-phone-branch", cx)
            .px_3()
            .py_1p5()
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_weight(FontWeight::MEDIUM)
                            .children(self.picker.clone()),
                    )
                    .child(
                        IconButton::new("git-phone-more", IconName::Ellipsis, "More Git actions")
                            .size(ControlSize::Large)
                            .on_click(cx.listener(move |this, e: &gpui::ClickEvent, _, cx| {
                                this.open_target_menu(
                                    Target::Branch(path.clone()),
                                    e.position(),
                                    cx,
                                )
                            })),
                    ),
            )
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .gap_2()
                    .pb_1()
                    .child(
                        div()
                            .flex_1()
                            // With less room, the buttons go below it.
                            .min_w(rems(7.))
                            .text_role(TextRole::Caption)
                            .text_color(color.hsla(cx))
                            .line_clamp(4)
                            .child(line),
                    )
                    .children(self.phone_sync_actions(repo, facts, cx)),
            )
            .into_any_element()
    }

    /// The one remote action the branch needs, and the way back to the base
    /// branch once the work is merged. The rest is in the menu.
    fn phone_sync_actions(
        &self,
        repo: &GitRepo,
        facts: &Facts,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !repo.has_remote || repo.detached {
            return None;
        }
        let group = self.group_of(repo, cx);
        let style = |waiting: bool| {
            // The commit button is the page's main action when there is one.
            if waiting && self.selected_changes().is_empty() {
                ButtonStyle::Solid
            } else {
                ButtonStyle::Filled
            }
        };
        let main = if let Some(activity) = facts.running(repo) {
            let stopping = self.cancelling.contains(&activity.id);
            let name = operation_of(activity).unwrap_or(RemoteOp::Sync).name();
            let label: SharedString = if stopping {
                "Stopping\u{2026}".into()
            } else {
                format!("Stop {}", name.to_lowercase()).into()
            };
            let id = activity.id.clone();
            ButtonLike::new("git-phone-stop", label.clone())
                .style(ButtonStyle::Filled)
                .size(ControlSize::Small)
                .disabled(stopping || !activity.actions.cancel)
                .child(Spinner::new().size(IconSize::Small))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| this.cancel_op(id.clone(), cx)))
                .into_any_element()
        } else if let Some(activity) = facts.failure(repo) {
            let op = operation_of(activity).unwrap_or(RemoteOp::Sync);
            let id = activity.id.clone();
            Button::new(
                "git-phone-retry",
                format!("Retry {}", op.name().to_lowercase()),
            )
            .icon(IconName::RotateCw)
            .style(style(true))
            .size(ControlSize::Small)
            .on_click(cx.listener(move |this, _, _, cx| this.retry_op(id.clone(), cx)))
            .into_any_element()
        } else {
            let action = super::remote::primary_action(repo);
            let (label, waiting) = rows::sync_label(repo);
            let state = op_state(repo, action.op, group.as_ref(), facts, &self.cancelling);
            let target = repo.clone();
            Button::new("git-phone-sync", label)
                .icon(if action.label == "Publish branch" {
                    IconName::CloudUpload
                } else {
                    op_icon(action.op)
                })
                .style(style(waiting))
                .size(ControlSize::Small)
                .disabled(state.disabled)
                .on_click(cx.listener(move |this, _, _, cx| this.run_op(&target, action.op, cx)))
                .into_any_element()
        };
        let back =
            (repo.primary_worktree && repo.merged_to_base && !repo.on_base_branch).then(|| {
                let op = RemoteOp::SwitchBase;
                let state = op_state(repo, op, group.as_ref(), facts, &self.cancelling);
                let target = repo.clone();
                Button::new("git-phone-base", format!("Back to {}", repo.base_branch))
                    .icon(op_icon(op))
                    .style(ButtonStyle::Filled)
                    .size(ControlSize::Small)
                    .disabled(state.disabled || state.activity.is_some())
                    .on_click(cx.listener(move |this, _, _, cx| this.run_op(&target, op, cx)))
            });
        Some(
            h_flex()
                .flex_none()
                .gap_2()
                .children(back)
                .child(main)
                .into_any_element(),
        )
    }

    fn phone_pr(
        &self,
        repo: &GitRepo,
        key: String,
        pr: &GithubPr,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let number = pr.number as u64;
        let (icon, tone, state) = state_glyph(&pr.state, pr.is_draft);
        let age = relative_time_label(Some(&pr.updated_at), RelativeStyle::Compact, now_ms());
        let about = [pr.author.clone().unwrap_or_default(), age]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" \u{b7} ");
        let path = repo.relative_path.clone();
        let pressed = cx.theme().colors.ghost.active;
        let (running, queued) = unfinished(&pr.checks);
        let glyph = match pr.checks.status {
            GithubChecksSummaryStatus::None => None,
            GithubChecksSummaryStatus::Failing => Some(CheckGroup::Failed),
            _ if running > 0 => Some(CheckGroup::Running),
            _ if queued > 0 => Some(CheckGroup::Queued),
            _ => Some(CheckGroup::Passed),
        };
        let checks = h_flex()
            .flex_1()
            .min_w_0()
            .gap_1p5()
            .children(glyph.map(|glyph| run_glyph(glyph, IconSize::Small)))
            .child(
                Label::new(rows::checks_line(&pr.checks))
                    .role(TextRole::Caption)
                    .color(match pr.checks.status {
                        GithubChecksSummaryStatus::None => TextColor::Muted,
                        _ => checks_tone(&pr.checks).into(),
                    })
                    .truncate(),
            );
        // Asked for in the card's menu.
        let runs = (self.expanded_pr == Some(number)).then(|| {
            v_flex()
                .w_full()
                .gap_1p5()
                .text_role(TextRole::Caption)
                .children(by_group(&pr.checks.runs).into_iter().map(|(group, run)| {
                    h_flex()
                        .w_full()
                        .min_w_0()
                        .gap_1p5()
                        .child(run_glyph(group, IconSize::Small))
                        .child(div().flex_1().min_w_0().truncate().child(run.name.clone()))
                        .child(
                            div()
                                .flex_none()
                                .text_color(cx.theme().colors.text.muted)
                                .child(group.label()),
                        )
                }))
        });
        let menu_key = key.clone();
        let menu = cx.listener(move |this, at: &Point<Pixels>, _, cx| {
            let shown = this.expanded_pr == Some(number);
            this.pr_menu
                .update(cx, |m, cx| m.show(&menu_key, number, shown, *at, cx));
        });
        let menu = Rc::new(menu);
        let on_more = menu.clone();
        card("git-phone-pr", cx)
            .role(Role::Button)
            .aria_label(format!("Open pull request #{number}: {}", pr.title))
            .px_3()
            .pt_1p5()
            .pb_2p5()
            .gap_1()
            .cursor_pointer()
            .active(move |s| s.bg(pressed))
            .on_click(cx.listener(move |this, _, _, cx| this.open_pull_request(&path, number, cx)))
            .on_menu_gesture(move |at, window, cx| menu(at, window, cx))
            .child(
                h_flex()
                    .w_full()
                    .min_w_0()
                    .gap_2()
                    .child(Icon::new(icon).size(IconSize::Medium).color(tone))
                    .child(
                        div()
                            .flex_none()
                            .text_color(cx.theme().status(tone).fg)
                            .child(format!("{state} #{number}")),
                    )
                    .child(
                        div().flex_1().min_w_0().child(
                            Label::new(about)
                                .role(TextRole::Caption)
                                .color(TextColor::Muted)
                                .truncate(),
                        ),
                    )
                    .child(
                        IconButton::new(
                            "git-phone-pr-more",
                            IconName::Ellipsis,
                            "Pull request actions",
                        )
                        .size(ControlSize::Large)
                        .on_click(move |e, window, cx| {
                            cx.stop_propagation();
                            on_more(&e.position(), window, cx)
                        }),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .font_weight(FontWeight::MEDIUM)
                    .line_clamp(3)
                    .child(pr.title.clone()),
            )
            .child(
                h_flex().w_full().gap_3().child(checks).child(
                    div()
                        .flex_none()
                        .font_mono()
                        .text_role(TextRole::Caption)
                        .child(DiffStat::new(pr.additions, pr.deletions)),
                ),
            )
            .children(runs)
            .into_any_element()
    }

    // ---------- several repositories ----------

    /// The repository on the page; a tap lists the others.
    fn phone_repo_switch(
        &self,
        repo: &GitRepo,
        repos: &[GitRepo],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let changed = repos.iter().filter(|r| r.change_count > 0).count();
        let several = self
            .group_of(repo, cx)
            .is_some_and(|group| group.repos.len() > 1);
        let name = if several && !repo.primary_worktree {
            format!("{} \u{b7} {}", repo.name, worktree_folder(repo))
        } else {
            repo.name.clone()
        };
        let detail = format!("{changed} of {} have changes", repos.len());
        let pressed = cx.theme().colors.ghost.active;
        let trigger = h_flex()
            .id("git-phone-repos")
            .role(Role::Button)
            .aria_label(format!("{name}: choose a repository"))
            .w_full()
            .min_w_0()
            .min_h(TOUCH_TARGET)
            .gap_3()
            .px_3()
            .rounded(radius::LG)
            .cursor_pointer()
            .active(move |s| s.bg(pressed))
            .on_click(cx.listener(|this, _, window, cx| this.phone_open_repos(window, cx)))
            .child(Icon::new(IconName::Folder).color(TextColor::Muted))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(Label::new(name).weight(FontWeight::MEDIUM).truncate())
                    .child(
                        Label::new(detail)
                            .role(TextRole::Caption)
                            .color(TextColor::Muted)
                            .truncate(),
                    ),
            )
            .child(
                Icon::new(IconName::ChevronsUpDown)
                    .size(IconSize::Small)
                    .color(TextColor::Muted),
            );
        let this = cx.weak_entity();
        Popover::new("git-phone-repos-sheet", trigger)
            .when_some(self.phone.repos.as_ref(), |el, (picker, _)| {
                el.content(picker.clone())
            })
            .on_dismiss(move |_, cx| {
                let _ = this.update(cx, |p, cx| p.phone_close_repos(cx));
            })
            .into_any_element()
    }

    fn phone_open_repos(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let facts = self.facts(cx);
        let groups = self.groups(cx);
        let count: usize = groups.iter().map(|g| g.repos.len()).sum();
        let sections = groups
            .iter()
            .map(|group| {
                let several = group.repos.len() > 1;
                let items = group.repos.iter().map(|repo| {
                    let branch = repo.current_branch.clone();
                    let branch = branch.unwrap_or_else(|| "detached".into());
                    let name = if several {
                        worktree_folder(repo)
                    } else {
                        group.name.clone()
                    };
                    let item = PickerItem::new(repo.relative_path.clone(), name)
                        .icon(if several && !repo.primary_worktree {
                            IconName::GitFork
                        } else {
                            IconName::Folder
                        })
                        .description(branch.clone())
                        .keyword(branch)
                        .checked(self.selected.as_deref() == Some(&repo.relative_path));
                    let item = if repo.change_count > 0 {
                        item.trailing(plural(repo.change_count, "change"))
                    } else {
                        item
                    };
                    if needs_attention(repo, &facts) {
                        item.tag("attention", Tone::Warning)
                    } else {
                        item
                    }
                });
                PickerSection::new(several.then(|| group.name.clone()), items.collect())
            })
            .collect();
        let picker = cx.new(|cx| {
            let mut picker = Picker::new("git-phone-repo-picker", PickerMode::Single, window, cx)
                .title("Repositories");
            if count >= SEARCH_FROM {
                picker = picker.searchable("Search repositories", window, cx);
            }
            picker.set_sections(sections, cx);
            picker
        });
        let events = cx.subscribe(&picker, |this, _, event, cx| match event {
            PickerEvent::Confirm(path) => this.select_repo(path, cx),
            PickerEvent::Dismiss => this.phone_close_repos(cx),
            _ => {}
        });
        picker.update(cx, |p, cx| p.focus(window, cx));
        self.phone.repos = Some((picker, events));
        cx.notify();
    }

    fn phone_close_repos(&mut self, cx: &mut Context<Self>) {
        self.phone.repos = None;
        cx.notify();
    }

    // ---------- files ----------

    fn phone_group(
        &self,
        group: FileGroup,
        title: &'static str,
        count: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let all = match group {
            FileGroup::Conflicts => None,
            FileGroup::Staged => Some((Op::Unstage, "Unstage all")),
            FileGroup::Unstaged => Some((Op::Stage, "Stage all")),
        };
        h_flex()
            .w_full()
            .min_h(TOUCH_TARGET)
            .pt_2()
            .pl_2()
            .gap_1p5()
            .child(Label::new(title).weight(FontWeight::MEDIUM))
            .child(Label::new(count.to_string()).color(TextColor::Muted))
            .child(div().flex_1())
            .children(all.map(|(op, label)| {
                Button::new(SharedString::from(format!("git-phone-all-{op:?}")), label)
                    .size(ControlSize::Large)
                    .disabled(self.busy > 0)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let keys = rows::files_of(&this.phone.rows, group);
                        this.request(op, keys, window, cx)
                    }))
            }))
            .children(all.map(|_| {
                IconButton::new(
                    SharedString::from(format!("git-phone-group-{group:?}")),
                    IconName::Ellipsis,
                    format!("{title}: more actions"),
                )
                .size(ControlSize::Large)
                .on_click(cx.listener(move |this, e: &gpui::ClickEvent, _, cx| {
                    this.open_target_menu(Target::Files(group), e.position(), cx)
                }))
            }))
            .into_any_element()
    }

    /// The menu of a group's heading.
    pub(super) fn phone_group_menu(
        &self,
        group: FileGroup,
        cx: &mut Context<Self>,
    ) -> Vec<MenuEntry> {
        let (discard, stash) = (cx.weak_entity(), cx.weak_entity());
        let busy = self.busy > 0;
        vec![
            MenuEntry::item("Stash all", move |_, cx| {
                let _ = stash.update(cx, |p, cx| p.stash(group.area(), Vec::new(), cx));
            })
            .icon(IconName::Archive)
            .disabled(busy),
            MenuEntry::item("Discard all", move |window, cx| {
                let _ = discard.update(cx, |p, cx| {
                    let keys = rows::files_of(&p.phone.rows, group);
                    p.request(Op::Discard, keys, window, cx)
                });
            })
            .icon(IconName::Undo2)
            .disabled(busy)
            .destructive(),
        ]
    }

    /// What the branch menu has on a phone besides the desktop's entries: the
    /// panel header's buttons.
    pub(super) fn phone_branch_menu(&self, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let this = cx.weak_entity();
        let mut entries = vec![
            MenuEntry::item("Refresh", move |_, cx| {
                let _ = this.update(cx, |p, cx| p.refresh(cx));
            })
            .icon(IconName::RefreshCw)
            .disabled(self.refreshing),
        ];
        if self.repos(cx).len() > 1 {
            entries.push(MenuEntry::Separator);
            entries.extend(self.bulk_menu(cx));
        }
        entries
    }

    fn phone_file(&self, group: FileGroup, key: GitKey, cx: &mut Context<Self>) -> AnyElement {
        let data = self.rows.borrow();
        let Some(change) = data.files.get(&key) else {
            return div().into_any_element();
        };
        let path = change.repo_path();
        let name = SharedString::from(path.rsplit('/').next().unwrap_or(path).to_string());
        let (state, tone, place) = rows::describe(change, group.area());
        let (op, icon, label) = match group {
            FileGroup::Conflicts => (Op::Stage, IconName::Check, "Mark as resolved"),
            FileGroup::Staged => (Op::Unstage, IconName::Minus, "Unstage"),
            FileGroup::Unstaged => (Op::Stage, IconName::Plus, "Stage"),
        };
        let id = |what: &str| SharedString::from(format!("git-phone-{what}-{group:?}-{path}"));
        let pressed = cx.theme().colors.ghost.active;
        let (open, held, more, act) = (key.clone(), key.clone(), key.clone(), key.clone());
        h_flex()
            .id(id("file"))
            .role(Role::Button)
            .aria_label(format!("{name}, {state}. Open the diff"))
            .w_full()
            .min_w_0()
            .min_h(rems(2.75))
            .pl_2()
            .rounded(radius::LG)
            .cursor_pointer()
            .active(move |s| s.bg(pressed))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.on_tree_event(&TreeEvent::Activate(open.clone()), cx)
            }))
            .on_menu_gesture(cx.listener(move |this, at: &Point<Pixels>, _, cx| {
                this.menu = Some((vec![held.clone()], *at));
                cx.notify();
            }))
            .child(FileIcon::new(&name, false, false).size(IconSize::Large))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .pl_3()
                    .child(
                        div()
                            .w_full()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            // The end tells similar names apart.
                            .text_ellipsis_middle()
                            .when(change.deleted(), |el| el.line_through())
                            .child(name.clone()),
                    )
                    .child(
                        h_flex()
                            .w_full()
                            .min_w_0()
                            .gap_1p5()
                            .text_role(TextRole::Caption)
                            .child(
                                div()
                                    .flex_none()
                                    .text_color(cx.theme().status(tone).fg)
                                    .child(state),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .max_w(relative(1.))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis_start()
                                    .text_color(cx.theme().colors.text.muted)
                                    .child(place),
                            ),
                    ),
            )
            .child(
                IconButton::new(id("stage"), icon, format!("{label} {name}"))
                    .size(ControlSize::Large)
                    .icon_size(IconSize::Medium)
                    .disabled(data.busy)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.request(op, vec![act.clone()], window, cx)
                    })),
            )
            .child(
                IconButton::new(
                    id("more"),
                    IconName::Ellipsis,
                    format!("More actions for {name}"),
                )
                .size(ControlSize::Large)
                .on_click(cx.listener(move |this, e: &gpui::ClickEvent, _, cx| {
                    cx.stop_propagation();
                    this.menu = Some((vec![more.clone()], e.position()));
                    cx.notify();
                })),
            )
            .into_any_element()
    }

    // ---------- committing ----------

    fn phone_commit_bar(&self, commit: Commit, cx: &mut Context<Self>) -> AnyElement {
        let label = commit.label;
        let content = match commit.prompt {
            Some(prompt) => Button::new("git-phone-commit", label)
                .icon(IconName::GitCommit)
                .style(ButtonStyle::Solid)
                .size(ControlSize::Large)
                .full_width()
                .on_click(cx.listener(move |this, _, window, cx| {
                    let prompt = prompt.clone();
                    this.hub.update(cx, |hub, cx| hub.new_draft(None, cx));
                    // Once the composer shows the draft. Sending it is left
                    // to the user, who may want to add to it.
                    window.defer(cx, move |window, cx| {
                        ComposerHost::append_once(&prompt, window, cx)
                    });
                }))
                .into_any_element(),
            // Not a disabled button: what to do has to be readable.
            None => h_flex()
                .min_h(TOUCH_TARGET)
                .justify_center()
                .gap_2()
                .child(
                    Icon::new(IconName::TriangleAlert)
                        .size(IconSize::Small)
                        .color(Tone::Warning),
                )
                .child(Label::new(label))
                .into_any_element(),
        };
        div()
            .flex_none()
            .w_full()
            .px_2()
            .pt_2()
            .pb_3()
            .border_t_1()
            .border_color(cx.theme().colors.border.variant)
            .child(content)
            .into_any_element()
    }
}

fn clean(cx: &App) -> AnyElement {
    let good = cx.theme().status(Tone::Success);
    v_flex()
        .w_full()
        .items_center()
        .px_6()
        .py(rems(3.5))
        .gap_1()
        .child(
            div()
                .mb_2()
                .size(rems(3.5))
                .flex()
                .items_center()
                .justify_center()
                .rounded(radius::LG)
                .bg(good.background)
                .child(
                    Icon::new(IconName::Check)
                        .size(IconSize::Large)
                        .color(Tone::Success),
                ),
        )
        .child(Label::new("No uncommitted changes").weight(FontWeight::MEDIUM))
        .child(
            div().text_center().child(
                Label::new("Files that you or an agent change appear here.")
                    .role(TextRole::Caption)
                    .color(TextColor::Muted),
            ),
        )
        .into_any_element()
}
