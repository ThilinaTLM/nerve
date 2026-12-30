//! An issue's centre tab: its description and comments, beside a sidebar with
//! the pull requests that close it, assignees, labels, milestone and the Nerve
//! conversations that mention it. Read only. A narrow pane has the sidebar as
//! one line above the description. The pane reads the issue again when the
//! model reports that it changed.

use std::collections::HashMap;

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, ScrollHandle, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Window, div, prelude::FluentBuilder, rems,
};
use nerve_client::contracts::operations::GithubIssueGet;
use nerve_client::contracts::{
    GithubIssue, GithubIssueGetParams, GithubIssueGetResult, GithubIssuePull,
};
use nerve_ui::components::{
    Avatar, Badge, Button, ButtonStyle, DetailRow, EmptyState, GroupLabel, PageList, ScrollbarExt,
    width_probe,
};
use nerve_ui::prelude::*;

use super::github_item::{
    CommentCard, Linked, MAIN_WIDTH, SIDEBAR_WIDTH, TitleRow, WIDE_PANE, chevron, counts_summary,
    details_toggle, linked_list, opened_at, section,
};
use super::page_select::{Area, PageSelect};
use super::pull_request::Section;
use crate::git_ui::issue_card::{label_chip, state_glyph};
use crate::git_ui::pr_card;
use crate::github::detail::resource_key;
use crate::github::issues::{IssueEvent, IssueModel};
use crate::hub::Hub;
use crate::markdown::MarkdownDoc;
use crate::model::assign;
use crate::project_index::ConversationsChanged;
use crate::relative_time::now_ms;
use crate::tabs::IssueTab;

pub struct IssuePane {
    tab: IssueTab,
    project: String,
    hub: Entity<Hub>,
    model: Entity<IssueModel>,
    started: bool,
    detail: Section<GithubIssueGetResult>,
    refreshing: bool,
    /// Rendered Markdown by comment id (`body` for the description).
    docs: HashMap<String, MarkdownDoc>,
    /// The narrow layout's details are open.
    details_open: bool,
    /// The pane has room for the sidebar, by the width last painted.
    wide: bool,
    linked: Vec<Linked>,
    linked_all: bool,
    select: PageSelect,
    scroll: ScrollHandle,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl IssuePane {
    pub fn new(tab: IssueTab, project: String, hub: Entity<Hub>, cx: &mut Context<Self>) -> Self {
        let (model, index, open) = {
            let hub = hub.read(cx);
            (hub.issues.clone(), hub.index.clone(), hub.open.clone())
        };
        let subscriptions = vec![
            cx.subscribe(&model, |this, _, event: &IssueEvent, cx| {
                let IssueEvent::Changed { repo, numbers } = event;
                if this.started && *repo == this.tab.repo && numbers.contains(&this.tab.number) {
                    this.load(true, cx);
                }
            }),
            cx.subscribe(&index, |this, _, changed: &ConversationsChanged, cx| {
                if changed.project_id == this.project {
                    this.sync_linked(cx);
                }
            }),
            cx.observe(&open, |this, _, cx| this.sync_linked(cx)),
        ];
        Self {
            tab,
            project,
            hub,
            model,
            started: false,
            detail: Section::default(),
            refreshing: false,
            docs: HashMap::new(),
            details_open: false,
            wide: true,
            linked: Vec::new(),
            linked_all: false,
            select: PageSelect::new(),
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    pub fn project(&self) -> &str {
        &self.project
    }

    /// The tab's title, once the issue is known.
    pub fn title(&self, cx: &App) -> Option<SharedString> {
        self.issue(cx).map(|issue| issue.title.clone().into())
    }

    /// Only the active tab loads.
    pub fn set_active(&mut self, active: bool, cx: &mut Context<Self>) {
        if active && !self.started {
            self.load(false, cx);
        }
    }

    /// The issue as last read, else as the list has it.
    fn issue<'a>(&'a self, cx: &'a App) -> Option<&'a GithubIssue> {
        let read = self.detail.data.as_ref().map(|detail| &detail.issue);
        read.or_else(|| self.model.read(cx).issue(&self.tab.repo, self.tab.number))
    }

    fn load(&mut self, silent: bool, cx: &mut Context<Self>) {
        self.started = true;
        let generation = self.detail.begin(silent);
        cx.notify();
        let params = GithubIssueGetParams {
            project_id: self.project.clone(),
            repo: self.tab.repo.clone(),
            number: self.tab.number.max(1),
        };
        let workbench = self.hub.read(cx).workbench.clone();
        cx.spawn(async move |this, cx| {
            let result = workbench.request::<GithubIssueGet>(&params).await;
            let result = result.map_err(|e| tracing::warn!("github.issue.get: {e}"));
            let _ = this.update(cx, |this, cx| {
                if this.detail.finish(generation, result) {
                    this.refreshing = false;
                    this.read_docs();
                    this.sync_linked(cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn read_docs(&mut self) {
        let Some(detail) = &self.detail.data else {
            return;
        };
        let body = ("body".to_string(), &detail.body);
        let comments = detail.comments.iter().map(|c| (c.id.clone(), &c.body));
        self.docs = std::iter::once(body)
            .chain(comments)
            .filter(|(_, text)| !text.trim().is_empty())
            .map(|(id, text)| (id, MarkdownDoc::new(text, false)))
            .collect();
    }

    /// The refresh button and the tab menu's Refresh: the list and this issue.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.refreshing = true;
        let repo = self.tab.repo.clone();
        self.model.update(cx, |model, cx| model.refresh(&repo, cx));
        self.load(self.detail.data.is_some(), cx);
    }

    /// Follows the project's conversations; repaints only when what the
    /// sidebar shows of them changed.
    fn sync_linked(&mut self, cx: &mut Context<Self>) {
        let detail = self.detail.data.as_ref();
        let key = detail.and_then(|detail| resource_key(&detail.issue.url));
        let linked = Linked::find(self.hub.read(cx), &self.project, key, cx);
        if assign(&mut self.linked, linked) {
            cx.notify();
        }
    }

    // ---------- rendering ----------

    fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let issue = self.issue(cx).cloned();
        let title = issue.as_ref().map(|issue| issue.title.clone());
        let pane = cx.entity().downgrade();
        let meta = issue.as_ref().map(|issue| {
            let (icon, tone, label) = state_glyph(&issue.state, issue.state_reason.as_deref());
            let author = issue.author.clone();
            h_flex()
                .min_h(ControlSize::Medium.height())
                .flex_wrap()
                .gap_1p5()
                .text_role(TextRole::Ui)
                .text_color(c.text.muted)
                .child(Badge::new(label).icon(icon).tone(tone))
                .child(Avatar::new(author.as_deref()))
                .child(
                    self.select
                        .header
                        .text("author", author.unwrap_or_else(|| "Deleted user".into())),
                )
                .child("\u{b7}")
                .child(opened_at(
                    "issue",
                    &self.select.header,
                    &issue.created_at,
                    now_ms(),
                ))
        });
        v_flex()
            .flex_none()
            .gap_1p5()
            .px_4()
            .pt_3()
            .pb_2()
            .border_b_1()
            .border_color(c.border.variant)
            .child(
                TitleRow {
                    prefix: "issue",
                    title: title.unwrap_or_else(|| "Loading issue".into()),
                    number: self.tab.number,
                    url: issue.map(|issue| issue.url),
                    refreshing: self.refreshing,
                }
                .render(
                    &self.select.header,
                    move |_, cx| {
                        let _ = pane.update(cx, |this, cx| this.refresh(cx));
                    },
                    cx,
                ),
            )
            .children(meta)
            .into_any_element()
    }

    fn comments(&self, detail: &GithubIssueGetResult, cx: &mut Context<Self>) -> AnyElement {
        if detail.comments.is_empty() {
            return Label::new("No comments yet.")
                .color(TextColor::Muted)
                .into_any_element();
        }
        let now = now_ms();
        let shown = detail.comments.len();
        let older = detail.issue.comment_count > shown as u64;
        let url = detail.issue.url.clone();
        v_flex()
            .gap_1p5()
            .child(GroupLabel::new("Comments").flush())
            .when(older, |el| {
                el.child(
                    h_flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            Label::new(format!(
                                "The newest {shown} of {} comments.",
                                detail.issue.comment_count
                            ))
                            .color(TextColor::Muted),
                        )
                        .child(
                            Button::new("issue-older", "Show all on GitHub")
                                .icon(IconName::ExternalLink)
                                .on_click(move |_, _, cx| {
                                    crate::markdown::links::open_web(&url, cx)
                                }),
                        ),
                )
            })
            .children(detail.comments.iter().map(|comment| {
                let doc = self.docs.get(&comment.id);
                CommentCard {
                    prefix: "issue",
                    id: comment.id.clone(),
                    author: comment.author.clone(),
                    at: comment.created_at.clone(),
                    note: None,
                    url: comment.url.clone(),
                    body: doc,
                }
                .render(&self.select.body, now, cx)
            }))
            .into_any_element()
    }

    /// Opens in Nerve when the pull request's repository is in the project.
    fn pull_row(&self, pull: &GithubIssuePull) -> DetailRow {
        let (icon, tone, state) = pr_card::state_glyph(&pull.state, pull.is_draft);
        let (hub, model) = (self.hub.clone(), self.model.clone());
        let (url, number) = (pull.url.clone(), pull.number);
        DetailRow::new(format!("issue-pull-{url}"), pull.title.clone())
            .detail(format!("#{number} \u{b7} {state}"))
            .leading(Icon::new(icon).size(IconSize::Medium).color(tone))
            .trailing(chevron())
            .on_open(format!("Open pull request #{number}"), move |_, cx| {
                let repo = model.read(cx).repository_of(&url).map(str::to_string);
                match repo {
                    Some(repo) => {
                        hub.update(cx, |hub, cx| hub.open_pull_request(&repo, number, cx))
                    }
                    None => crate::markdown::links::open_web(&url, cx),
                }
            })
    }

    /// The sidebar's sections; empty ones are left out.
    fn details(&self, issue: &GithubIssue, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let heading = |text: &'static str| GroupLabel::new(text).flush();
        let mut sections = Vec::new();
        if !issue.pulls.is_empty() {
            let rows = issue.pulls.iter().map(|pull| self.pull_row(pull));
            let list = PageList::new("issue-pulls", "Pull requests").rows(rows);
            sections.push(section(heading("Pull requests"), list));
        }
        if !issue.assignees.is_empty() {
            let rows = issue.assignees.iter().map(|user| {
                DetailRow::new(format!("issue-assignee-{}", user.login), user.login.clone())
                    .truncate()
                    .leading(Avatar::new(Some(&user.login)))
            });
            let list = PageList::new("issue-assignees", "Assignees").rows(rows);
            sections.push(section(heading("Assignees"), list));
        }
        if !issue.labels.is_empty() {
            let chips = issue.labels.iter().map(label_chip);
            let chips = h_flex().flex_wrap().gap_1p5().children(chips);
            sections.push(section(heading("Labels"), chips));
        }
        if let Some(milestone) = &issue.milestone {
            let milestone = Label::new(milestone.clone());
            sections.push(section(heading("Milestone"), milestone));
        }
        if !self.linked.is_empty() {
            let pane = cx.entity().downgrade();
            let on_more = Box::new(move |_: &mut Window, cx: &mut App| {
                let _ = pane.update(cx, |this, cx| {
                    this.linked_all = !this.linked_all;
                    cx.notify();
                });
            });
            let all = self.linked_all;
            sections.push(linked_list(
                "issue",
                &self.linked,
                all,
                &self.hub,
                on_more,
                cx,
            ));
        }
        sections
    }

    fn collapsed(&self, issue: &GithubIssue, cx: &mut Context<Self>) -> Option<AnyElement> {
        let summary = counts_summary(&[
            (issue.pulls.len(), "pull request"),
            (issue.assignees.len(), "assignee"),
            (issue.labels.len(), "label"),
            (usize::from(issue.milestone.is_some()), "milestone"),
            (self.linked.len(), "conversation"),
        ])?;
        let pane = cx.entity().downgrade();
        let toggle = details_toggle("issue", summary, self.details_open, move |_, cx| {
            let _ = pane.update(cx, |this, cx| {
                this.details_open = !this.details_open;
                cx.notify();
            });
        });
        Some(
            v_flex()
                .gap_3()
                .child(toggle)
                .when(self.details_open, |el| el.children(self.details(issue, cx)))
                .into_any_element(),
        )
    }

    fn body(&self, detail: &GithubIssueGetResult, cx: &mut Context<Self>) -> AnyElement {
        let description = match self.docs.get("body") {
            Some(doc) => div()
                .text_role(TextRole::Body)
                .child(self.select.body.markdown("body", doc, cx))
                .into_any_element(),
            None => Label::new("No description provided.")
                .color(TextColor::Muted)
                .into_any_element(),
        };
        let main = v_flex()
            .flex_1()
            .min_w_0()
            .max_w(rems(MAIN_WIDTH))
            .gap_8()
            .child(description)
            .child(self.comments(detail, cx));
        let page = div().px_4().pt_4().pb_10();
        if !self.wide {
            let details = self.collapsed(&detail.issue, cx);
            return page
                .child(v_flex().gap_4().children(details).child(main))
                .into_any_element();
        }
        let details = self.details(&detail.issue, cx);
        page.child(
            h_flex()
                .items_start()
                .gap_8()
                .child(main)
                .when(!details.is_empty(), |el| {
                    el.child(
                        v_flex()
                            .id("issue-sidebar")
                            .role(gpui::Role::Complementary)
                            .aria_label("Details")
                            .flex_none()
                            .w(rems(SIDEBAR_WIDTH))
                            .gap_5()
                            .children(details),
                    )
                }),
        )
        .into_any_element()
    }

    /// Placeholder lines while the issue loads.
    fn skeleton(&self, cx: &App) -> AnyElement {
        let background = cx.theme().colors.element.background;
        v_flex()
            .id("issue-skeleton")
            .role(gpui::Role::Status)
            .aria_label("Loading issue")
            .gap_3()
            .px_4()
            .py_4()
            .max_w(rems(MAIN_WIDTH))
            .children([0.2, 1., 1., 0.66, 1., 0.66].map(|width| {
                div()
                    .h_3()
                    .w(gpui::relative(width))
                    .rounded_md()
                    .bg(background)
            }))
            .into_any_element()
    }
}

impl Focusable for IssuePane {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for IssuePane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let background = cx.theme().colors.surface.editor;
        let pane = cx.entity().downgrade();
        self.select.begin();
        let header = self.header(cx);
        let content = match (&self.detail.data, self.detail.failed) {
            (Some(detail), _) => div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(
                    self.select.layer(
                        Area::Body,
                        div()
                            .id("issue-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .child(self.body(detail, cx)),
                        |this: &mut Self| &mut this.select,
                        cx,
                    ),
                )
                .vertical_scrollbar("issue-scrollbar", &self.scroll)
                .into_any_element(),
            (None, true) => EmptyState::new("Issue unavailable", "")
                .icon(IconName::TriangleAlert)
                .action(
                    Button::new("issue-retry", "Retry")
                        .icon(IconName::RotateCcw)
                        .style(ButtonStyle::Outlined)
                        .on_click(cx.listener(|this, _, _, cx| this.load(false, cx))),
                )
                .into_any_element(),
            (None, false) => self.skeleton(cx),
        };
        self.select.frame(&self.scroll, window);
        let header =
            (self.select).layer(Area::Header, header, |this: &mut Self| &mut this.select, cx);
        v_flex()
            .id("issue-pane")
            .key_context("IssuePane")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if this.select.key(event, &this.docs, cx) {
                    cx.notify();
                }
            }))
            .relative()
            .size_full()
            .min_w_0()
            .bg(background)
            .child(width_probe(move |width, window, cx| {
                let wide = width >= window.rem_size() * WIDE_PANE;
                let _ = pane.update(cx, |this, cx| {
                    if assign(&mut this.wide, wide) {
                        cx.notify();
                    }
                });
            }))
            .child(header)
            .child(content)
    }
}
