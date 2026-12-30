//! A pull request's centre tab: header with its actions, and the
//! Conversation, Commits, Checks and Files changed tabs. A port of the web's
//! `PullRequestCenterHost.svelte`, `GitHubPrPane.svelte`, `pr-tabs` and
//! `pr-view-loader`. The shared model ([`crate::github::PrModel`]) holds the
//! list summary and does the merge and checkout; this pane loads the PR's
//! own sections and reloads them when the model reports the PR changed.
//!
//! A section that fails shows a neutral retry state: the daemon reports its
//! failures as activities in the header notifications.

mod checks;
mod commits;
mod conversation;
mod file_tree;
mod files;
mod header;

use std::collections::HashMap;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nerve_client::contracts::operations::{
    GithubPrChecksGet, GithubPrCommitsGet, GithubPrConversationGet, GithubPrFileDiffGet,
    GithubPrFilesGet, GithubPrInitialGet, GithubPrOverviewGet,
};
use nerve_client::contracts::{
    GithubChecksSummary, GithubPrCommitsGetResult, GithubPrConversation, GithubPrCore,
    GithubPrFileDiff, GithubPrFilesGetResult, GithubPrInitialGetParams, GithubPrOverview,
    Operation,
};
use nerve_ui::components::tree::{TreeEvent, TreeView};
use nerve_ui::components::{Button, ButtonStyle, DiffStat, EmptyState, SectionTab, width_probe};
use nerve_ui::prelude::*;

use crate::diff_view::{DiffContent, DiffInput, DiffState, DiffView, DiffViewEvent};
use crate::git_ui::pr_card::run_glyph;
use crate::github::checks::summarize;
use crate::github::detail::file_diff_params;
use crate::github::merge::Method;
use crate::github::{PrEvent, PrModel};
use crate::hub::Hub;
use crate::markdown::MarkdownDoc;
use crate::model::assign;
use crate::project_index::ConversationsChanged;
use crate::tabs::PullRequestTab;
use crate::views::github_item::{Linked, WIDE_PANE};
use crate::views::page_select::{Area, PageSelect};

use file_tree::{FileKey, FileRows};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrTab {
    Conversation,
    Commits,
    Checks,
    Files,
}

/// One section of the PR: its data, whether a first load runs, and whether
/// the last load failed.
pub(crate) struct Section<T> {
    pub data: Option<T>,
    pub loading: bool,
    pub failed: bool,
    /// Bumped by every load, so that only the newest answer applies.
    generation: u64,
}

impl<T> Default for Section<T> {
    fn default() -> Self {
        Self {
            data: None,
            loading: false,
            failed: false,
            generation: 0,
        }
    }
}

impl<T> Section<T> {
    pub(crate) fn begin(&mut self, silent: bool) -> u64 {
        self.generation += 1;
        if !silent {
            self.loading = self.data.is_none();
        }
        self.generation
    }

    /// Applies an answer; `false` when a newer load superseded it.
    pub(crate) fn finish(&mut self, generation: u64, result: Result<T, ()>) -> bool {
        if generation != self.generation {
            return false;
        }
        self.loading = false;
        match result {
            Ok(data) => {
                self.data = Some(data);
                self.failed = false;
            }
            Err(()) => self.failed = true,
        }
        true
    }
}

pub struct PullRequestPane {
    tab: PullRequestTab,
    project: String,
    hub: Entity<Hub>,
    model: Entity<PrModel>,
    active: bool,
    started: bool,
    current: PrTab,
    core: Section<GithubPrCore>,
    conversation: Section<GithubPrConversation>,
    overview: Section<GithubPrOverview>,
    commits: Section<GithubPrCommitsGetResult>,
    checks: Section<GithubChecksSummary>,
    files: Section<GithubPrFilesGetResult>,
    diffs: HashMap<String, Section<GithubPrFileDiff>>,
    selected_file: Option<String>,
    method: Option<Method>,
    refreshing: bool,
    /// Rendered Markdown by entry id (`body` for the description).
    docs: HashMap<String, MarkdownDoc>,
    /// The narrow layout's collapsed details are open.
    details_open: bool,
    /// The pane has room for the sidebar, by the width last painted.
    wide: bool,
    /// Conversations that created or mentioned the PR.
    linked: Vec<Linked>,
    linked_all: bool,
    diff_view: Entity<DiffView>,
    select: PageSelect,
    scroll: HashMap<PrTab, ScrollHandle>,
    file_tree: Entity<TreeView<FileKey>>,
    file_rows: FileRows,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl PullRequestPane {
    pub fn new(
        tab: PullRequestTab,
        project: String,
        hub: Entity<Hub>,
        cx: &mut Context<Self>,
    ) -> Self {
        let model = hub.read(cx).prs.clone();
        let diff_view = cx.new(|cx| DiffView::new("pr-file-diff", cx));
        let file_rows = FileRows::default();
        let file_tree = file_tree::view(file_rows.clone(), cx);
        let (index, open) = {
            let hub = hub.read(cx);
            (hub.index.clone(), hub.open.clone())
        };
        let subscriptions = vec![
            cx.observe(&model, |this, _, cx| {
                this.sync_open_file(cx);
                cx.notify()
            }),
            cx.subscribe(&model, |this, _, event: &PrEvent, cx| {
                let PrEvent::Changed { repo, numbers } = event;
                if *repo == this.tab.repo && numbers.contains(&this.tab.number) {
                    this.reload(cx);
                }
            }),
            cx.subscribe(&index, |this, _, changed: &ConversationsChanged, cx| {
                if changed.project_id == this.project {
                    this.sync_linked(cx);
                }
            }),
            cx.observe(&open, |this, _, cx| this.sync_linked(cx)),
            cx.subscribe(&file_tree, |this, _, event: &TreeEvent<FileKey>, cx| {
                if let TreeEvent::Activate(FileKey::File(path))
                | TreeEvent::Secondary(FileKey::File(path)) = event
                {
                    this.select_file(path.clone(), cx);
                }
            }),
            cx.subscribe(
                &diff_view,
                |this, _, event: &DiffViewEvent, cx| match event {
                    DiffViewEvent::Retry => {
                        if let Some(path) = this.selected_file.clone() {
                            this.load_diff(&path, false, cx);
                        }
                    }
                    DiffViewEvent::OpenFile { line } => {
                        if let Some(path) = this.checked_out_path(cx) {
                            crate::files::open::open_path(&path, Some(*line), cx);
                        }
                    }
                },
            ),
        ];
        Self {
            tab,
            project,
            hub,
            model,
            active: false,
            started: false,
            current: PrTab::Conversation,
            core: Section::default(),
            conversation: Section::default(),
            overview: Section::default(),
            commits: Section::default(),
            checks: Section::default(),
            files: Section::default(),
            diffs: HashMap::new(),
            selected_file: None,
            method: None,
            refreshing: false,
            docs: HashMap::new(),
            details_open: false,
            wide: true,
            linked: Vec::new(),
            linked_all: false,
            diff_view,
            select: PageSelect::new(),
            scroll: HashMap::new(),
            file_tree,
            file_rows,
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    pub fn project(&self) -> &str {
        &self.project
    }

    /// Only the active tab loads.
    pub fn set_active(&mut self, active: bool, cx: &mut Context<Self>) {
        self.active = active;
        if active && !self.started {
            self.started = true;
            self.load_initial(false, cx);
        }
    }

    // ---------- loading ----------

    fn params(&self) -> GithubPrInitialGetParams {
        GithubPrInitialGetParams {
            number: self.tab.number.max(1),
            project_id: self.project.clone(),
            repo: self.tab.repo.clone(),
        }
    }

    /// Runs `O` for this PR and hands the answer (or failure) to `done`.
    fn fetch<O>(
        &self,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Result<O::Result, ()>, &mut Context<Self>) + 'static,
    ) where
        O: Operation<Params = GithubPrInitialGetParams>,
        O::Result: 'static,
    {
        let params = self.params();
        let workbench = self.hub.read(cx).workbench.clone();
        cx.spawn(async move |this, cx| {
            let result = workbench.request::<O>(&params).await.map_err(|e| {
                tracing::warn!("{}: {e}", O::METHOD);
            });
            let _ = this.update(cx, |this, cx| done(this, result, cx));
        })
        .detach();
    }

    /// The core, conversation and overview in one request.
    fn load_initial(&mut self, silent: bool, cx: &mut Context<Self>) {
        let generations = (
            self.core.begin(silent),
            self.conversation.begin(silent),
            self.overview.begin(silent),
        );
        cx.notify();
        self.fetch::<GithubPrInitialGet>(cx, move |this, result, cx| {
            match result {
                Ok(initial) => {
                    this.apply_core(generations.0, Ok(initial.core), cx);
                    this.sync_linked(cx);
                    this.apply_conversation(generations.1, Ok(initial.conversation));
                    this.overview.finish(generations.2, Ok(initial.overview));
                }
                Err(()) => {
                    this.core.finish(generations.0, Err(()));
                    this.conversation.finish(generations.1, Err(()));
                    this.overview.finish(generations.2, Err(()));
                }
            }
            this.refreshing = false;
            cx.notify();
        });
    }

    fn apply_core(
        &mut self,
        generation: u64,
        result: Result<GithubPrCore, ()>,
        cx: &mut Context<Self>,
    ) {
        let head_before = self.core.data.as_ref().map(|c| c.head_ref_oid.clone());
        let head_after = result.as_ref().ok().map(|c| c.head_ref_oid.clone());
        if self.core.finish(generation, result)
            && head_before.is_some()
            && head_before != head_after
        {
            // New commits: the file list and diffs are of the old head.
            self.diffs.clear();
            self.files.data = None;
            if self.current == PrTab::Files {
                self.load_files(true, cx);
            }
        }
    }

    fn apply_conversation(&mut self, generation: u64, result: Result<GithubPrConversation, ()>) {
        if let Ok(conversation) = &result {
            self.docs.clear();
            self.docs
                .insert("body".into(), MarkdownDoc::new(&conversation.body, false));
            for entry in crate::github::detail::timeline(conversation) {
                self.docs
                    .insert(entry.id(), MarkdownDoc::new(entry.body(), false));
            }
        }
        self.conversation.finish(generation, result);
    }

    fn load_conversation(&mut self, silent: bool, cx: &mut Context<Self>) {
        let generation = self.conversation.begin(silent);
        cx.notify();
        self.fetch::<GithubPrConversationGet>(cx, move |this, result, cx| {
            this.apply_conversation(generation, result);
            cx.notify();
        });
    }

    fn load_overview(&mut self, silent: bool, cx: &mut Context<Self>) {
        let generation = self.overview.begin(silent);
        self.fetch::<GithubPrOverviewGet>(cx, move |this, result, cx| {
            this.overview.finish(generation, result);
            cx.notify();
        });
    }

    fn load_commits(&mut self, silent: bool, cx: &mut Context<Self>) {
        let generation = self.commits.begin(silent);
        cx.notify();
        self.fetch::<GithubPrCommitsGet>(cx, move |this, result, cx| {
            this.commits.finish(generation, result);
            cx.notify();
        });
    }

    fn load_checks(&mut self, silent: bool, cx: &mut Context<Self>) {
        let generation = self.checks.begin(silent);
        cx.notify();
        self.fetch::<GithubPrChecksGet>(cx, move |this, result, cx| {
            this.checks.finish(generation, result.map(|r| r.checks));
            cx.notify();
        });
    }

    fn load_files(&mut self, silent: bool, cx: &mut Context<Self>) {
        let generation = self.files.begin(silent);
        cx.notify();
        self.fetch::<GithubPrFilesGet>(cx, move |this, result, cx| {
            if this.files.finish(generation, result)
                && let Some(files) = &this.files.data
            {
                let first = file_tree::show(&this.file_tree, &this.file_rows, &files.files, cx);
                // The first file shows until the user picks another.
                let keep = this
                    .selected_file
                    .as_ref()
                    .is_some_and(|p| files.files.iter().any(|f| &f.path == p));
                if !keep {
                    this.selected_file = first;
                    if let Some(path) = this.selected_file.clone() {
                        this.file_tree.update(cx, |tree, cx| {
                            tree.update_model(cx, |model| model.select(&FileKey::File(path)))
                        });
                    }
                }
                if let Some(path) = this.selected_file.clone() {
                    this.load_diff(&path, true, cx);
                }
            }
            cx.notify();
        });
    }

    /// The selected file's path in the project when the PR's head branch is
    /// checked out there (the diff is then what the working tree holds, give
    /// or take local edits); `None` otherwise.
    fn checked_out_path(&self, cx: &App) -> Option<String> {
        let head = &self.core.data.as_ref()?.head_ref_name;
        let (_, repo) = self.model.read(cx).checkout_of(&self.tab.repo, head, cx)?;
        let file = self.selected_file.as_deref()?;
        Some(match repo.relative_path.trim_end_matches('/') {
            "." | "" => file.to_string(),
            dir => format!("{dir}/{file}"),
        })
    }

    /// Open file shows only for a PR whose head branch is checked out.
    fn sync_open_file(&mut self, cx: &mut Context<Self>) {
        let can_open = self.checked_out_path(cx).is_some();
        self.diff_view
            .update(cx, |view, cx| view.set_can_open_file(can_open, cx));
    }

    /// One file's diff at the PR's current head.
    fn load_diff(&mut self, path: &str, silent: bool, cx: &mut Context<Self>) {
        let (Some(core), Some(file)) = (
            self.core.data.as_ref(),
            self.files
                .data
                .as_ref()
                .and_then(|f| f.files.iter().find(|f| f.path == path)),
        ) else {
            return;
        };
        let Some(params) =
            file_diff_params(&self.project, &self.tab.repo, self.tab.number, core, file)
        else {
            return;
        };
        let generation = self
            .diffs
            .entry(path.to_string())
            .or_default()
            .begin(silent);
        let workbench = self.hub.read(cx).workbench.clone();
        let path = path.to_string();
        self.sync_diff(cx);
        cx.spawn(async move |this, cx| {
            let result = workbench
                .request::<GithubPrFileDiffGet>(&params)
                .await
                .map_err(|e| tracing::warn!("github.pr.file.diff.get: {e}"));
            let _ = this.update(cx, |this, cx| {
                this.diffs
                    .entry(path.clone())
                    .or_default()
                    .finish(generation, result);
                this.sync_diff(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Shows the selected file's diff state in the diff view.
    fn sync_diff(&mut self, cx: &mut Context<Self>) {
        self.sync_open_file(cx);
        let Some(path) = self.selected_file.clone() else {
            return;
        };
        let state = match self.diffs.get(&path) {
            None => DiffState::Loading,
            Some(section) => match &section.data {
                Some(diff) => DiffState::Content(diff_input(diff)),
                None if section.failed => DiffState::Error("File diff unavailable".into()),
                None => DiffState::Loading,
            },
        };
        self.diff_view
            .update(cx, |view, cx| view.set_state(state, cx));
    }

    /// The PR changed upstream: reload what is shown, without the skeletons.
    fn reload(&mut self, cx: &mut Context<Self>) {
        if !self.started {
            return;
        }
        self.load_initial(true, cx);
        if self.commits.data.is_some() {
            self.load_commits(true, cx);
        }
        if self.checks.data.is_some() || self.current == PrTab::Checks {
            self.load_checks(true, cx);
        }
        if self.files.data.is_some() {
            self.load_files(true, cx);
        }
    }

    /// The refresh button (and the tab menu's Refresh): probe GitHub, then
    /// reload.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.refreshing = true;
        let (repo, number) = (self.tab.repo.clone(), self.tab.number);
        self.model
            .update(cx, |model, cx| model.refresh(&repo, Some(number), cx));
        if self.started {
            self.reload(cx);
        } else {
            // A background tab refreshes by loading for the first time.
            self.started = true;
            self.load_initial(false, cx);
        }
        cx.notify();
    }

    fn select_tab(&mut self, tab: PrTab, cx: &mut Context<Self>) {
        self.current = tab;
        match tab {
            PrTab::Conversation => {}
            PrTab::Commits if self.commits.data.is_none() => self.load_commits(false, cx),
            PrTab::Checks if self.checks.data.is_none() => self.load_checks(false, cx),
            PrTab::Files if self.files.data.is_none() => self.load_files(false, cx),
            _ => {}
        }
        if tab == PrTab::Files {
            self.sync_diff(cx);
        }
        cx.notify();
    }

    fn select_file(&mut self, path: String, cx: &mut Context<Self>) {
        if self.selected_file.as_ref() == Some(&path) {
            return;
        }
        self.selected_file = Some(path.clone());
        if self.diffs.get(&path).is_none_or(|d| d.data.is_none()) {
            self.load_diff(&path, false, cx);
        } else {
            self.sync_diff(cx);
        }
        cx.notify();
    }

    fn retry(&mut self, tab: PrTab, cx: &mut Context<Self>) {
        match tab {
            PrTab::Conversation => {
                self.load_conversation(false, cx);
                self.load_overview(false, cx);
            }
            PrTab::Commits => self.load_commits(false, cx),
            PrTab::Checks => self.load_checks(false, cx),
            PrTab::Files => self.load_files(false, cx),
        }
    }

    /// The checks shown: the PR's own load, else the list summary's.
    fn checks_data(&self, cx: &App) -> Option<GithubChecksSummary> {
        self.checks.data.clone().or_else(|| {
            self.model
                .read(cx)
                .pr(&self.tab.repo, self.tab.number)
                .map(|pr| pr.checks.clone())
        })
    }

    fn url(&self, cx: &App) -> Option<String> {
        self.core.data.as_ref().map(|c| c.url.clone()).or_else(|| {
            self.model
                .read(cx)
                .pr(&self.tab.repo, self.tab.number)
                .map(|p| p.url.clone())
        })
    }

    fn scroll_handle(&mut self, tab: PrTab) -> ScrollHandle {
        self.scroll.entry(tab).or_default().clone()
    }

    // ---------- rendering ----------

    /// The scrolling content of a tab, whose texts can be selected.
    fn selectable_body(&self, content: impl IntoElement, cx: &Context<Self>) -> impl IntoElement {
        self.select
            .layer(Area::Body, content, |this: &mut Self| &mut this.select, cx)
    }

    /// Call after building the content: the header, whose texts can be
    /// selected too.
    fn finish_select(
        &mut self,
        header: AnyElement,
        window: &mut Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let scroll = self.scroll_handle(self.current);
        self.select.frame(&scroll, window);
        self.select
            .layer(Area::Header, header, |this: &mut Self| &mut this.select, cx)
    }

    fn tab(&self, tab: PrTab, label: &'static str, cx: &mut Context<Self>) -> SectionTab {
        SectionTab::new(SharedString::from(format!("pr-tab-{tab:?}")), label)
            .selected(self.current == tab)
            .on_click(cx.listener(move |this, _, _, cx| this.select_tab(tab, cx)))
    }

    fn tabs_strip(&self, cx: &mut Context<Self>) -> AnyElement {
        let comments = self
            .conversation
            .data
            .as_ref()
            .map_or(0, |c| c.comments.len() + c.reviews.len());
        let commits = self.commits.data.as_ref().map_or(0, |c| c.commits.len());
        let checks = self.checks_data(cx).map(|c| summarize(&c.runs));
        let core = self.core.data.as_ref();
        let c = cx.theme().colors.clone();
        h_flex()
            .id("pr-tabs")
            .role(gpui::Role::TabList)
            .aria_label("Pull request sections")
            .flex_none()
            .flex_wrap()
            .gap_1()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(c.border.variant)
            .child(
                self.tab(PrTab::Conversation, "Conversation", cx)
                    .count(comments),
            )
            .child(self.tab(PrTab::Commits, "Commits", cx).count(commits))
            .child(
                self.tab(PrTab::Checks, "Checks", cx)
                    .count(checks.as_ref().map_or(0, |c| c.total))
                    .map(|tab| match checks.as_ref().and_then(|c| c.lead()) {
                        Some(group) => tab.mark(group.label(), run_glyph(group, IconSize::XSmall)),
                        None => tab,
                    }),
            )
            .child(
                self.tab(PrTab::Files, "Files changed", cx)
                    .count(core.map_or(0, |c| c.changed_files as usize))
                    .map(|tab| match core {
                        Some(core) => tab.trailing(DiffStat::new(core.additions, core.deletions)),
                        None => tab,
                    }),
            )
            .into_any_element()
    }

    /// A neutral retry state for a section that failed.
    fn unavailable(&self, label: &str, tab: PrTab, cx: &mut Context<Self>) -> AnyElement {
        v_flex()
            .items_start()
            .gap_2()
            .px_4()
            .py_4()
            .child(Label::new(format!("{label} unavailable")).color(TextColor::Muted))
            .child(
                Button::new(SharedString::from(format!("pr-retry-{tab:?}")), "Retry")
                    .icon(IconName::RotateCcw)
                    .style(ButtonStyle::Outlined)
                    .on_click(cx.listener(move |this, _, _, cx| this.retry(tab, cx))),
            )
            .into_any_element()
    }

    /// Placeholder lines while a section loads.
    fn skeleton(&self, label: &str, rows: usize, cx: &App) -> AnyElement {
        let c = &cx.theme().colors;
        v_flex()
            .id("pr-skeleton")
            .gap_3()
            .px_4()
            .py_4()
            .max_w(gpui::rems(48.))
            .aria_label(label.to_string())
            .child(
                div()
                    .h_3()
                    .w(gpui::rems(6.))
                    .rounded_md()
                    .bg(c.element.background),
            )
            .children((0..rows).map(|ix| {
                let width = if ix % 3 == 2 {
                    gpui::relative(0.66)
                } else {
                    gpui::relative(1.)
                };
                div().h_3().w(width).rounded_md().bg(c.element.background)
            }))
            .into_any_element()
    }
}

impl Focusable for PullRequestPane {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for PullRequestPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        let summary = self
            .model
            .read(cx)
            .pr(&self.tab.repo, self.tab.number)
            .cloned();
        let pane = cx.entity().downgrade();
        self.select.begin();
        let root = v_flex()
            .id("pull-request-pane")
            .key_context("PullRequestPane")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if this.select.key(event, &this.docs, cx) {
                    cx.notify();
                }
            }))
            .relative()
            .size_full()
            .min_w_0()
            .bg(c.surface.editor)
            .child(width_probe(move |width, window, cx| {
                let wide = width >= window.rem_size() * WIDE_PANE;
                let _ = pane.update(cx, |this, cx| {
                    if assign(&mut this.wide, wide) {
                        cx.notify();
                    }
                });
            }));
        let core = self.core.data.clone();
        let header = self.header(core.as_ref(), summary.as_ref(), cx);
        if core.is_none() {
            let header = self.finish_select(header, window, cx);
            if self.core.failed && !self.core.loading {
                return root
                    .child(header)
                    .child(
                        EmptyState::new("Pull request unavailable", "")
                            .icon(IconName::TriangleAlert)
                            .action(
                                Button::new("pr-retry-core", "Retry")
                                    .icon(IconName::RotateCcw)
                                    .style(ButtonStyle::Outlined)
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.load_initial(false, cx)),
                                    ),
                            ),
                    )
                    .into_any_element();
            }
            return root
                .child(header)
                .child(self.skeleton("Loading pull request", 6, cx))
                .into_any_element();
        }
        let body = match self.current {
            PrTab::Conversation => self.conversation_tab(cx),
            PrTab::Commits => self.commits_tab(cx),
            PrTab::Checks => self.checks_tab(cx),
            PrTab::Files => self.files_tab(cx),
        };
        let header = self.finish_select(header, window, cx);
        root.child(header)
            .child(self.tabs_strip(cx))
            .child(div().flex_1().min_h_0().child(body))
            .into_any_element()
    }
}

/// The diff view's input for a PR file diff.
fn diff_input(diff: &GithubPrFileDiff) -> DiffInput {
    let (path, content) = match diff {
        GithubPrFileDiff::Text {
            path,
            original,
            modified,
            ..
        } => (
            path.clone(),
            DiffContent::Text {
                original: original.clone(),
                modified: modified.clone(),
            },
        ),
        GithubPrFileDiff::Binary { path, .. } => (path.clone(), DiffContent::Binary),
        GithubPrFileDiff::Unavailable { path, reason, .. } => (
            path.clone(),
            DiffContent::Unavailable(
                match crate::github::merge::wire_name(reason).as_str() {
                    "content-too-large" => "This file is too large for a complete in-app diff.",
                    "repository-unavailable" => "The source repository is no longer available.",
                    _ => "GitHub could not provide complete content for this file.",
                }
                .to_string(),
            ),
        ),
    };
    DiffInput {
        path,
        content,
        empty: "The file metadata changed without a text difference.".into(),
    }
}
