//! The repository list: repository and worktree rows with their status
//! glyphs, keyboard navigation, the hover hint and the row menus. Ports
//! `GitRepoTree.svelte`.

use std::time::Duration;

use gpui::{
    AnyElement, App, ElementId, KeyDownEvent, MouseButton, MouseDownEvent, Pixels, Point,
    SharedString, div, px,
};
use nerve_ui::components::panel_scroll_body;

use super::remote::{Glyph, can_sync, failure_detail, idle_glyph, pr_glyph, sync_glyph};
use super::repos::{
    Facts, Nav, Shown, branch_row_id, collapsed_summary, group_row_id, nav_rows, navigate,
    sync_state,
};
use super::*;
use crate::git_ui::branch_model::split_branch_name;

/// The row height, in rems.
pub(super) const ROW_REMS: f32 = 1.5;
const HINT_DELAY: Duration = Duration::from_millis(120);

/// What a row menu is for.
#[derive(Clone)]
pub(super) enum Target {
    Group(String),
    Branch(String),
    /// The header's all-repositories menu.
    Bulk,
}

pub(super) fn remote_icon(repo: &GitRepo, active: bool) -> AnyElement {
    let (icon, color): (IconName, TextColor) = if !repo.has_remote {
        (IconName::CloudOff, TextColor::Muted)
    } else if repo.has_github_remote {
        (
            IconName::GithubMark,
            if active {
                TextColor::Accent
            } else {
                TextColor::Muted
            },
        )
    } else {
        (
            IconName::Cloud,
            if active {
                TextColor::Accent
            } else {
                TextColor::Muted
            },
        )
    };
    let label = if !repo.has_remote {
        "No remote"
    } else if repo.has_github_remote {
        "GitHub remote"
    } else {
        "Remote (not GitHub)"
    };
    div()
        .id(SharedString::from(format!(
            "remote-icon-{}",
            repo.relative_path
        )))
        .flex_none()
        .tooltip(Tooltip::text(label))
        .child(Icon::new(icon).size(IconSize::Small).color(color))
        .into_any_element()
}

/// A small icon button of a row's status cluster.
fn glyph_button(
    id: impl Into<ElementId>,
    glyph: &Glyph,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let hover = cx.theme().colors.ghost.hover;
    div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(20.))
        .rounded_sm()
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .tooltip(Tooltip::text(glyph.label.clone()))
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            on_click(window, cx)
        })
        .child(if glyph.spinner {
            Spinner::new().size(IconSize::XSmall).into_any_element()
        } else {
            Icon::new(glyph.icon.unwrap_or(IconName::Dot))
                .size(IconSize::XSmall)
                .color(glyph.tone)
                .into_any_element()
        })
        .into_any_element()
}

fn change_count(
    id: impl Into<ElementId>,
    count: u64,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> Option<AnyElement> {
    if count == 0 {
        return None;
    }
    let c = &cx.theme().colors;
    let hover = c.ghost.hover;
    Some(
        div()
            .id(id)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .h(px(20.))
            .min_w(px(20.))
            .px_0p5()
            .rounded_sm()
            .cursor_pointer()
            .text_role(TextRole::Caption)
            .text_color(c.text.default)
            .hover(move |s| s.bg(hover))
            .tooltip(Tooltip::text(format!(
                "{count} changed {}",
                if count == 1 { "file" } else { "files" }
            )))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                on_click(window, cx)
            })
            .child(count.to_string())
            .into_any_element(),
    )
}

fn read_error_marker(facts: &Facts, repo: &GitRepo) -> Option<AnyElement> {
    let error = facts.read_error(repo)?;
    Some(
        div()
            .id(SharedString::from(format!(
                "read-error-{}",
                repo.relative_path
            )))
            .flex_none()
            .tooltip(Tooltip::text(format!(
                "Couldn't read this repository. Showing the last known state. {}",
                error
                    .detail
                    .clone()
                    .unwrap_or_else(|| error.message.clone())
            )))
            .child(
                Icon::new(IconName::TriangleAlert)
                    .size(IconSize::XSmall)
                    .color(Tone::Warning),
            )
            .into_any_element(),
    )
}

fn branch_name(
    repo: &GitRepo,
    emphasised: bool,
    warning: gpui::Hsla,
    default: gpui::Hsla,
) -> AnyElement {
    let title = format!(
        "{}\n{}",
        repo.current_branch.as_deref().unwrap_or("detached"),
        repo.abs_dir
    );
    match repo.current_branch.as_deref().filter(|_| !repo.detached) {
        None => div()
            .id(SharedString::from(format!("branch-{}", repo.relative_path)))
            .min_w_0()
            .truncate()
            .text_color(warning)
            .child("detached")
            .tooltip(Tooltip::text(repo.abs_dir.clone()))
            .into_any_element(),
        Some(name) => {
            let (head, tail) = split_branch_name(name);
            h_flex()
                .id(SharedString::from(format!("branch-{}", repo.relative_path)))
                .min_w_0()
                .overflow_hidden()
                .tooltip(Tooltip::text(title))
                .when(emphasised, |el| el.text_color(default))
                .child(
                    div()
                        .min_w(rems(if tail.is_empty() { 0. } else { 3. }))
                        .truncate()
                        .child(head),
                )
                .child(div().flex_none().child(tail))
                .into_any_element()
        }
    }
}

impl GitPanel {
    pub(super) fn is_open(&self, key: &str, forced: bool) -> bool {
        forced || self.expanded.contains(key)
    }

    /// Search or a filter is active: matching repositories show their branches.
    pub(super) fn forced_open(&self) -> bool {
        !self.query.trim().is_empty() || self.filter != Filter::All
    }

    pub(super) fn toggle_group(&mut self, key: &str, open: bool, cx: &mut Context<Self>) {
        if open {
            self.expanded.insert(key.to_string());
        } else {
            self.expanded.remove(key);
        }
        self.expansion_known = true;
        self.save_view(cx);
        cx.notify();
    }

    pub(super) fn open_section(&mut self, id: &str, cx: &mut Context<Self>) {
        if self
            .layout
            .collapsed
            .get(id)
            .copied()
            .unwrap_or(id == "changes")
        {
            self.layout = self.layout.with_collapsed(id, false);
            self.save_layout(cx);
        }
    }

    pub(super) fn open_changes(&mut self, path: &str, cx: &mut Context<Self>) {
        self.select_repo(path, cx);
        self.open_section("changes", cx);
        cx.notify();
    }

    /// Double-clicking a branch row opens the branch picker for that worktree.
    pub(super) fn open_branch_picker(
        &mut self,
        path: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_repo(path, cx);
        self.open_section("branch", cx);
        self.ensure_picker(window, cx);
        if let Some(picker) = self.picker.clone() {
            picker.update(cx, |p, cx| p.open_popover(window, cx));
        }
        cx.notify();
    }

    /// Hover or focus rests on a branch: it may be selected soon.
    pub(super) fn hint(&mut self, repo: &str, delay: Duration, cx: &mut Context<Self>) {
        self.hint_task = None;
        if self.selected.as_deref() == Some(repo) || self.last_hint.as_deref() == Some(repo) {
            return;
        }
        let repo = repo.to_string();
        let git = self.git.clone();
        self.hint_task = Some(cx.spawn(async move |this, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
            }
            let _ = this.update(cx, |this, cx| {
                this.last_hint = Some(repo.clone());
                git.update(cx, |g, cx| g.hint(repo, cx));
            });
        }));
    }

    pub(super) fn open_target_menu(
        &mut self,
        target: Target,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.repo_menu = Some((target, position));
        cx.notify();
    }

    fn on_list_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let facts = self.facts(cx);
        let shown = self.shown(&facts, cx);
        let forced = self.forced_open();
        let rows = nav_rows(&shown, |k| self.is_open(k, forced));
        let current = self
            .cursor
            .clone()
            .or_else(|| self.selected.as_deref().map(branch_row_id));
        let Some(nav) = navigate(&rows, current.as_deref(), e.keystroke.key.as_str()) else {
            return;
        };
        cx.stop_propagation();
        let unprefixed = |id: &str| id[2..].to_string();
        match nav {
            Nav::Focus(id) => {
                self.cursor = Some(id);
            }
            Nav::Expand(id) => self.toggle_group(&unprefixed(&id), true, cx),
            Nav::Collapse(id) => self.toggle_group(&unprefixed(&id), false, cx),
            Nav::Toggle(id) => {
                let key = unprefixed(&id);
                // A collapsed single checkout is selected directly.
                let single = shown
                    .iter()
                    .find(|s| s.group.key == key)
                    .filter(|s| !self.is_open(&key, forced) && s.group.repos.len() == 1)
                    .map(|s| s.group.repos[0].relative_path.clone());
                match single {
                    Some(path) => self.select_repo(&path, cx),
                    None => {
                        let open = self.is_open(&key, forced);
                        self.toggle_group(&key, !open, cx)
                    }
                }
            }
            Nav::Select(id) => self.select_repo(&unprefixed(&id), cx),
        }
        if let Some(path) = self.cursor.as_deref().and_then(|c| c.strip_prefix("b:")) {
            let path = path.to_string();
            self.hint(&path, Duration::ZERO, cx);
        }
        let _ = window;
        cx.notify();
    }

    /// The repository list: rows, keyboard model and scrolling.
    pub(super) fn repo_list(
        &mut self,
        shown: &[Shown],
        facts: &Facts,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let forced = self.forced_open();
        // The cursor ring is for keyboard navigation only, not after a click.
        let focused =
            self.list_focus.contains_focused(window, cx) && window.last_input_was_keyboard();
        let mut rows: Vec<AnyElement> = Vec::new();
        for entry in shown {
            let open = self.is_open(&entry.group.key, forced);
            rows.push(self.group_row(entry, open, facts, focused, cx));
            if open {
                for repo in &entry.repos {
                    rows.push(self.branch_row(&entry.group, repo, facts, focused, cx));
                }
            }
        }
        if rows.is_empty() {
            rows.push(
                div()
                    .px_2()
                    .py_3()
                    .child(Label::new("No repository matches.").color(TextColor::Muted))
                    .into_any_element(),
            );
        }
        let list = v_flex()
            .id("git-repo-list")
            .role(gpui::Role::Tree)
            .aria_label("Repositories")
            .key_context("GitRepoList")
            .track_focus(&self.list_focus)
            .on_key_down(
                cx.listener(|this, e: &KeyDownEvent, window, cx| this.on_list_key(e, window, cx)),
            )
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.list_scroll)
            .px_1()
            .py_1p5()
            .gap_0p5()
            .children(rows);
        panel_scroll_body("git-list-scrollbar", &self.list_scroll, list).into_any_element()
    }

    fn row_base(
        &self,
        id: &str,
        selected: bool,
        focused: bool,
        cx: &App,
    ) -> gpui::Stateful<gpui::Div> {
        let c = &cx.theme().colors;
        let (hover, sel, ring) = (c.ghost.hover, c.ghost.selected, c.border.focused);
        let cursor = focused && self.cursor.as_deref() == Some(id);
        h_flex()
            .id(SharedString::from(format!("git-row-{id}")))
            .role(gpui::Role::TreeItem)
            .w_full()
            .min_w_0()
            .h(ControlSize::Medium.height())
            .gap_1p5()
            .pr_1()
            .rounded_md()
            .cursor_pointer()
            .text_role(TextRole::Ui)
            .border_1()
            .border_color(gpui::transparent_black())
            .hover(move |s| s.bg(hover))
            .when(selected, move |el| el.bg(sel))
            .when(cursor, move |el| el.border_color(ring))
    }

    fn group_row(
        &self,
        entry: &Shown,
        open: bool,
        facts: &Facts,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let group = &entry.group;
        let id = group_row_id(&group.key);
        let selected_here = entry
            .repos
            .iter()
            .any(|r| Some(&r.relative_path) == self.selected.as_ref());
        let summary = collapsed_summary(&group.repos, facts);
        let only = (group.repos.len() == 1).then(|| group.repos[0].clone());
        let primary = group.primary().clone();
        let this = cx.entity().downgrade();
        let key = group.key.clone();
        let (click_key, menu_key) = (key.clone(), key.clone());
        let chevron = if open {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let name = div()
            .id(SharedString::from(format!("group-name-{key}")))
            .min_w_0()
            .truncate()
            .tooltip(Tooltip::text(primary.abs_dir.clone()))
            .child(group.name.clone());
        let mut row = self
            .row_base(&id, !open && selected_here, focused, cx)
            .pl_2()
            .child(
                // The expand state is a corner chevron badge on the remote icon.
                div()
                    .relative()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(16.))
                    .child(remote_icon(&primary, selected_here))
                    .child(
                        div()
                            .absolute()
                            .right(px(-4.))
                            .bottom(px(-4.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(10.))
                            .rounded_full()
                            .bg(cx.theme().colors.surface.chrome)
                            .child(
                                Icon::new(chevron)
                                    .size(IconSize::XSmall)
                                    .color(TextColor::Muted),
                            ),
                    ),
            );
        row = match only
            .as_ref()
            .filter(|r| !open && !r.detached && r.current_branch.is_some())
        {
            // A collapsed single checkout: its branch follows the name.
            Some(only) => {
                let (select, picker) = (this.clone(), this.clone());
                let (a, b) = (only.relative_path.clone(), only.relative_path.clone());
                row.child(name)
                    .children(read_error_marker(facts, only))
                    .child(
                        div()
                            .id(SharedString::from(format!("group-branch-{key}")))
                            .min_w_0()
                            .truncate()
                            .px_1()
                            .rounded_sm()
                            .text_color(cx.theme().colors.text.muted)
                            .hover({
                                let hover = cx.theme().colors.ghost.hover;
                                move |s| s.bg(hover)
                            })
                            .tooltip(Tooltip::text(format!(
                                "Select {}\n{}",
                                only.current_branch.as_deref().unwrap_or_default(),
                                only.abs_dir
                            )))
                            .on_click(move |e, window, cx| {
                                cx.stop_propagation();
                                let path = a.clone();
                                if e.click_count() >= 2 {
                                    let path = b.clone();
                                    let _ = picker.update(cx, |p, cx| {
                                        p.open_branch_picker(&path, window, cx)
                                    });
                                } else {
                                    let _ = select.update(cx, |p, cx| p.select_repo(&path, cx));
                                }
                            })
                            .child(only.current_branch.clone().unwrap_or_default()),
                    )
            }
            None => row.child(name).children(
                (!open)
                    .then(|| {
                        group
                            .repos
                            .iter()
                            .find(|r| facts.read_error(r).is_some())
                            .and_then(|r| read_error_marker(facts, r))
                    })
                    .flatten(),
            ),
        };
        if !open {
            let mut cluster = h_flex().ml_auto().flex_none().gap_1p5();
            let sync_target = summary.sync_repo.clone();
            if let (Some(glyph), Some(repo)) = (
                {
                    let (op, failure) =
                        failure_detail(summary.sync_repo.as_ref().unwrap_or(&primary), facts);
                    sync_glyph(&summary.sync, op.as_deref(), failure.as_deref())
                },
                sync_target,
            ) {
                let this = this.clone();
                cluster = cluster.child(glyph_button(
                    SharedString::from(format!("sync-{id}")),
                    &glyph,
                    move |_, cx| {
                        let repo = repo.clone();
                        let _ = this.update(cx, |p, cx| p.click_sync(&repo, cx));
                    },
                    cx,
                ));
            } else if let Some(only) = only.as_ref().filter(|r| can_sync(r)) {
                let (this, repo) = (this.clone(), only.clone());
                cluster = cluster.child(glyph_button(
                    SharedString::from(format!("sync-{id}")),
                    &idle_glyph(true),
                    move |_, cx| {
                        let repo = repo.clone();
                        let _ = this.update(cx, |p, cx| p.click_sync(&repo, cx));
                    },
                    cx,
                ));
            } else if only.is_none() && primary.has_remote {
                let (this, repo) = (this.clone(), primary.clone());
                cluster = cluster.child(glyph_button(
                    SharedString::from(format!("sync-{id}")),
                    &idle_glyph(false),
                    move |_, cx| {
                        let repo = repo.clone();
                        let _ = this.update(cx, |p, cx| p.run_op(&repo, RemoteOp::Fetch, cx));
                    },
                    cx,
                ));
            }
            if let Some((repo, pr)) = &summary.pr {
                let (this, path, number) =
                    (this.clone(), repo.relative_path.clone(), pr.number as u64);
                cluster = cluster.child(glyph_button(
                    SharedString::from(format!("pr-{id}")),
                    &pr_glyph(pr),
                    move |_, cx| {
                        let path = path.clone();
                        let _ = this.update(cx, |p, cx| p.open_pull_request(&path, number, cx));
                    },
                    cx,
                ));
            }
            let (this, key, only_path) = (
                this.clone(),
                key.clone(),
                only.as_ref().map(|r| r.relative_path.clone()),
            );
            cluster = cluster.children(change_count(
                SharedString::from(format!("changes-{id}")),
                summary.changes,
                move |_, cx| {
                    let _ = this.update(cx, |p, cx| match &only_path {
                        Some(path) => p.open_changes(path, cx),
                        None => p.toggle_group(&key, true, cx),
                    });
                },
                cx,
            ));
            row = row.child(cluster);
        }
        let this = cx.entity().downgrade();
        row.on_click(move |_, _, cx| {
            let _ = this.update(cx, |p, cx| {
                p.cursor = Some(group_row_id(&click_key));
                let open = p.is_open(&click_key, p.forced_open());
                p.toggle_group(&click_key, !open, cx)
            });
        })
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                this.open_target_menu(Target::Group(menu_key.clone()), e.position, cx)
            }),
        )
        .into_any_element()
    }

    fn branch_row(
        &self,
        group: &Group,
        repo: &GitRepo,
        facts: &Facts,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = branch_row_id(&repo.relative_path);
        let selected = self.selected.as_deref() == Some(&repo.relative_path);
        let state = sync_state(repo, facts);
        let (op, failure) = failure_detail(repo, facts);
        let this = cx.entity().downgrade();
        let path = repo.relative_path.clone();
        let (click_path, menu_path, hover_path) = (path.clone(), path.clone(), path.clone());
        let mut cluster = h_flex().ml_auto().flex_none().gap_1p5();
        let sync_glyph = sync_glyph(&state, op.as_deref(), failure.as_deref())
            .or_else(|| can_sync(repo).then(|| idle_glyph(true)));
        if let Some(glyph) = sync_glyph {
            let (this, repo) = (this.clone(), repo.clone());
            cluster = cluster.child(glyph_button(
                SharedString::from(format!("sync-{id}")),
                &glyph,
                move |_, cx| {
                    let repo = repo.clone();
                    let _ = this.update(cx, |p, cx| p.click_sync(&repo, cx));
                },
                cx,
            ));
        }
        if let Some(pr) = facts.pr(repo) {
            let (this, path, number) = (this.clone(), path.clone(), pr.number as u64);
            cluster = cluster.child(glyph_button(
                SharedString::from(format!("pr-{id}")),
                &pr_glyph(pr),
                move |_, cx| {
                    let path = path.clone();
                    let _ = this.update(cx, |p, cx| p.open_pull_request(&path, number, cx));
                },
                cx,
            ));
        }
        let (this_changes, changes_path) = (this.clone(), path.clone());
        cluster = cluster.children(change_count(
            SharedString::from(format!("changes-{id}")),
            repo.change_count,
            move |_, cx| {
                let path = changes_path.clone();
                let _ = this_changes.update(cx, |p, cx| p.open_changes(&path, cx));
            },
            cx,
        ));
        let muted = cx.theme().colors.text.muted;
        let (dbl, cursor_id) = (this.clone(), id.clone());
        self.row_base(&id, selected, focused, cx)
            .pl_6()
            .when(!selected, move |el| el.text_color(muted))
            .child(branch_name(
                repo,
                selected,
                cx.theme().status(Tone::Warning).fg,
                cx.theme().colors.text.default,
            ))
            .children(read_error_marker(facts, repo))
            .when(repo.primary_worktree && group.repos.len() > 1, |el| {
                el.child(
                    div()
                        .id(SharedString::from(format!("primary-{path}")))
                        .flex_none()
                        .tooltip(Tooltip::text(format!(
                            "Primary worktree \u{b7} {}",
                            group.primary().abs_dir
                        )))
                        .child(Icon::new(IconName::House).size(IconSize::XSmall)),
                )
            })
            .child(cluster)
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if *hovered {
                    this.hint(&hover_path, HINT_DELAY, cx);
                } else {
                    this.hint_task = None;
                }
            }))
            .on_click(move |e, window, cx| {
                let _ = dbl.update(cx, |p, cx| {
                    p.cursor = Some(cursor_id.clone());
                    if e.click_count() >= 2 {
                        p.open_branch_picker(&click_path, window, cx);
                    } else {
                        p.select_repo(&click_path, cx);
                    }
                });
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    this.open_target_menu(Target::Branch(menu_path.clone()), e.position, cx)
                }),
            )
            .into_any_element()
    }
}
