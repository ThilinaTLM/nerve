//! The Pull Requests panel: the project's open pull requests grouped by
//! GitHub repository, with search, quick filters (All, Mine, Review), the
//! filter menu (drafts, labels, sort), a row menu and a card per PR. A port
//! of the web's `PullRequestsPanel.svelte` and `GitPullRequestsContent.svelte`.
//! The list rules live in [`crate::github`]; the data in the store's PR model;
//! the card in [`crate::git_ui::pr_card`].
//!
//! Not ported: the repository headers do not stay at the top while scrolling.

mod filters;
mod menu;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, Pixels, Point, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, Subscription, Task, Window, div, prelude::FluentBuilder,
};
use nerve_client::contracts::GithubPr;
use nerve_ui::components::{
    EmptyState, SearchField, SegmentOption, SegmentedControl, panel_scroll_body,
};
use nerve_ui::prelude::*;

use crate::git_ui::pr_card::PrCard;
use crate::github::filters::{ListOptions, Preferences, Quick, group_by_repository, quick_counts};
use crate::github::overview::Status;
use crate::github::{PrEvent, PrModel};
use crate::shell::dock::DockSide;
use crate::shell::panel::Panel;
use crate::store::Store;

use self::menu::Menu;

/// A repository's matching PRs, copied out of the model so rendering can
/// borrow the panel again.
struct OwnedGroup {
    name: String,
    repository: String,
    truncated: bool,
    prs: Vec<(GithubPr, bool)>,
}

/// What one render reads of the model.
struct View {
    status: Status,
    repository_count: usize,
    groups: Vec<OwnedGroup>,
    matches: usize,
    counts: [usize; 3],
    has_open: bool,
    refreshing: bool,
    can_refresh: bool,
    viewer: Option<String>,
    notice: Option<String>,
}

pub struct PullRequestsPanel {
    store: Entity<Store>,
    model: Entity<PrModel>,
    search: Entity<TextArea>,
    query: String,
    /// The card whose check runs are listed: (repository, number).
    expanded: Option<(String, u64)>,
    filters: filters::FilterMenu,
    menu: Option<Menu>,
    menu_focus: FocusHandle,
    scroll: ScrollHandle,
    /// The row menu's merge status read, in flight.
    merge_task: Option<Task<()>>,
    visible: bool,
    _subscriptions: Vec<Subscription>,
}

impl PullRequestsPanel {
    pub fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        let model = store.read(cx).prs.clone();
        let search = cx.new(|cx| {
            let mut area = TextArea::new(cx)
                .placeholder("Search repo, title, #number, author")
                .single_line(true);
            area.set_intercept_navigation(true);
            area
        });
        let subscriptions = vec![
            cx.observe(&model, |_, _, cx| cx.notify()),
            cx.observe(&store, |_, _, cx| cx.notify()),
            cx.subscribe(&model, |this, _, event: &PrEvent, cx| {
                let PrEvent::Changed { .. } = event;
                this.menu_data_changed(cx);
            }),
            cx.subscribe(&search, |this, search, e: &TextAreaEvent, cx| match e {
                TextAreaEvent::Changed => {
                    this.query = search.read(cx).text().to_string();
                    cx.notify();
                }
                TextAreaEvent::Navigate(NavKey::Escape) => {
                    search.update(cx, |s, cx| s.clear(cx));
                }
                _ => {}
            }),
        ];
        Self {
            store,
            model,
            search,
            query: String::new(),
            expanded: None,
            filters: filters::FilterMenu::default(),
            menu: None,
            menu_focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            merge_task: None,
            visible: false,
            _subscriptions: subscriptions,
        }
    }

    fn project(&self, cx: &App) -> Option<String> {
        self.store.read(cx).selected_project.clone()
    }

    fn preferences(&self, cx: &mut Context<Self>) -> Preferences {
        match self.project(cx) {
            Some(project) => self
                .model
                .update(cx, |model, cx| model.preferences(&project, cx)),
            None => Preferences::default(),
        }
    }

    fn set_preferences(&mut self, preferences: Preferences, cx: &mut Context<Self>) {
        if let Some(project) = self.project(cx) {
            self.model.update(cx, |model, cx| {
                model.set_preferences(&project, preferences, cx)
            });
        }
    }

    fn open(&self, repo: &str, number: u64, cx: &mut App) {
        let repo = repo.to_string();
        self.store
            .update(cx, |s, cx| s.open_pull_request(&repo, number, cx));
    }

    fn toggle_checks(&mut self, repo: &str, number: u64, cx: &mut Context<Self>) {
        let key = (repo.to_string(), number);
        self.expanded = if self.expanded.as_ref() == Some(&key) {
            None
        } else {
            Some(key)
        };
        cx.notify();
    }

    // ---------- rendering ----------

    fn note(&self, text: impl Into<SharedString>) -> AnyElement {
        div()
            .px_2()
            .py_1()
            .text_role(TextRole::Ui)
            .child(Label::new(text).color(TextColor::Muted))
            .into_any_element()
    }

    fn skeletons(&self, cx: &App) -> AnyElement {
        let c = &cx.theme().colors;
        v_flex()
            .id("pr-panel-loading")
            .role(gpui::Role::Status)
            .aria_label("Loading pull requests")
            .gap_1p5()
            .px_2()
            .py_0p5()
            .children((0..3).map(|_| {
                v_flex()
                    .gap_1()
                    .px_2p5()
                    .py_2()
                    .child(
                        div()
                            .h_3()
                            .w(gpui::relative(0.4))
                            .rounded_md()
                            .bg(c.element.background),
                    )
                    .child(
                        div()
                            .h_3()
                            .w(gpui::relative(0.9))
                            .rounded_md()
                            .bg(c.element.background),
                    )
                    .child(
                        div()
                            .h_3()
                            .w(gpui::relative(0.3))
                            .rounded_md()
                            .bg(c.element.background),
                    )
            }))
            .into_any_element()
    }

    fn filter_bar(&self, counts: [usize; 3], quick: Quick, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        v_flex()
            .flex_none()
            .gap_1p5()
            .px_2()
            .pb_1p5()
            .child(SearchField::new(&self.search))
            .child(
                SegmentedControl::new("pr-quick-filter", "Quick filter")
                    .options([
                        SegmentOption::new("all", format!("All {}", counts[0])),
                        SegmentOption::new("mine", format!("Mine {}", counts[1])),
                        SegmentOption::new("review", format!("Review {}", counts[2])),
                    ])
                    .selected(Some(match quick {
                        Quick::All => "all",
                        Quick::Mine => "mine",
                        Quick::Review => "review",
                    }))
                    .on_select(move |id, _, cx| {
                        let quick = match id.as_ref() {
                            "mine" => Quick::Mine,
                            "review" => Quick::Review,
                            _ => Quick::All,
                        };
                        let _ = this.update(cx, |this, cx| {
                            let mut prefs = this.preferences(cx);
                            prefs.quick = quick;
                            this.set_preferences(prefs, cx);
                        });
                    }),
            )
            .into_any_element()
    }

    fn group_section(&self, group: &OwnedGroup, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let repository = group.repository.clone();
        v_flex()
            .child(
                h_flex()
                    .gap_1p5()
                    .pt_2()
                    .pb_1()
                    .text_role(TextRole::Caption)
                    .text_color(c.text.muted)
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(c.text.default)
                            .child(group.name.clone()),
                    )
                    .child(group.prs.len().to_string()),
            )
            .child(v_flex().gap_1p5().py_1p5().children(group.prs.iter().map(
                |(pr, checked_out)| {
                    let number = pr.number as u64;
                    let key = (repository.clone(), number);
                    let (open_repo, toggle_repo, menu_repo) =
                        (repository.clone(), repository.clone(), repository.clone());
                    let card = PrCard::new(format!("pr-{repository}-{number}"), pr.clone())
                        .expanded(self.expanded.as_ref() == Some(&key))
                        .checked_out(*checked_out)
                        .on_toggle_checks({
                            let this = cx.entity().downgrade();
                            move |_, cx| {
                                let _ = this.update(cx, |this, cx| {
                                    this.toggle_checks(&toggle_repo, number, cx)
                                });
                            }
                        })
                        .on_menu({
                            let this = cx.entity().downgrade();
                            move |position: Point<Pixels>, _, cx| {
                                let _ = this.update(cx, |this, cx| {
                                    this.open_menu(&menu_repo, number, position, cx)
                                });
                            }
                        });
                    let this = cx.entity().downgrade();
                    card.on_open(move |_, cx| {
                        let _ = this.update(cx, |this, cx| this.open(&open_repo, number, cx));
                    })
                },
            )))
            .when(group.truncated, |el| {
                el.child(self.note(
                    "More open pull requests exist than are listed here. Open the repository on GitHub for the rest.",
                ))
            })
            .into_any_element()
    }

    fn header(
        &self,
        matches: Option<usize>,
        ready: bool,
        refreshing: bool,
        can_refresh: bool,
        viewer: Option<String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let filters = self.filter_button(cx);
        PanelHeader::new("Pull requests")
            .when_some(matches.filter(|n| *n > 0), |h, n| h.count(n.to_string()))
            .actions(
                ready
                    .then(|| {
                        [
                            filters,
                            IconButton::new(
                                "pr-refresh",
                                IconName::RefreshCw,
                                match (refreshing, viewer) {
                                    (true, _) => "Refreshing pull requests".to_string(),
                                    (false, Some(viewer)) => {
                                        format!("Refresh PRs \u{b7} signed in as {viewer}")
                                    }
                                    (false, None) => "Refresh PRs".to_string(),
                                },
                            )
                            .size(ControlSize::Medium)
                            .disabled(!can_refresh)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.model.update(cx, |m, cx| m.refresh_all(cx))
                            }))
                            .into_any_element(),
                        ]
                    })
                    .into_iter()
                    .flatten(),
            )
            .into_any_element()
    }
}

impl Panel for PullRequestsPanel {
    const ID: &'static str = "pull-requests";
    const ICON: IconName = IconName::GitPullRequest;
    const DEFAULT_SIDE: DockSide = DockSide::Right;

    fn title(&self, _cx: &App) -> SharedString {
        "Pull Requests".into()
    }

    fn on_visibility(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.visible = visible;
        self.model
            .update(cx, |model, cx| model.set_panel_visible(visible, cx));
    }
}

impl Render for PullRequestsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.menu.is_some() && !self.menu_focus.contains_focused(window, cx) {
            window.focus(&self.menu_focus, cx);
        }
        let prefs = self.preferences(cx);
        let root = v_flex().size_full().key_context("PullRequestsPanel");
        if self.project(cx).is_none() {
            return root
                .child(self.header(None, false, false, false, None, cx))
                .child(EmptyState::new(
                    "No project selected.",
                    "Use the projects button in the title bar to get started.",
                ))
                .into_any_element();
        }
        let view = {
            let model = self.model.read(cx);
            let overview = model.overview();
            let groups = group_by_repository(
                &overview.sources,
                &ListOptions {
                    query: &self.query,
                    quick: prefs.quick,
                    filters: &prefs.filters,
                },
            );
            let can_refresh =
                !(overview.loading || overview.refreshing) && !overview.sources.is_empty();
            View {
                status: overview.status,
                repository_count: overview.repository_count,
                matches: groups.iter().map(|g| g.prs.len()).sum(),
                counts: quick_counts(&overview.sources, &prefs.filters),
                has_open: overview
                    .sources
                    .iter()
                    .any(|s| s.prs.iter().any(|pr| pr.state == "OPEN")),
                refreshing: overview.loading || overview.refreshing,
                can_refresh,
                viewer: overview.viewer.clone(),
                notice: overview.notice.clone(),
                groups: groups
                    .into_iter()
                    .map(|g| OwnedGroup {
                        name: g.name,
                        repository: g.repository,
                        truncated: g.truncated,
                        prs: g
                            .prs
                            .into_iter()
                            .map(|(pr, out)| (pr.clone(), out))
                            .collect(),
                    })
                    .collect(),
            }
        };
        let ready = view.status == Status::Ready;
        let can_refresh = view.can_refresh;
        let header = self.header(
            ready.then_some(view.matches),
            ready,
            view.refreshing,
            can_refresh,
            view.viewer.clone(),
            cx,
        );
        let notice = view.notice.clone().map(|text| {
            let c = cx.theme().colors.clone();
            h_flex()
                .flex_none()
                .gap_1()
                .mx_2()
                .mb_1()
                .px_2()
                .py_1()
                .rounded_md()
                .bg(c.destructive.background)
                .text_color(c.destructive.fg)
                .text_role(TextRole::Caption)
                .child(div().flex_1().min_w_0().child(text))
                .child(
                    IconButton::new(
                        "pr-retry",
                        IconName::RotateCcw,
                        "Retry refreshing pull requests",
                    )
                    .size(ControlSize::Compact)
                    .disabled(!can_refresh)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model.update(cx, |m, cx| m.refresh_all(cx))
                    })),
                )
        });
        let body: AnyElement = if view.repository_count == 0 {
            self.note("No GitHub repositories in this project.")
        } else {
            match view.status {
                Status::Unavailable => self.note("GitHub CLI (gh) is not installed."),
                Status::Unauthenticated => self.note("Not authenticated. Run `gh auth login`."),
                Status::Loading => self.skeletons(cx),
                Status::Ready => {
                    let sections: Vec<AnyElement> = view
                        .groups
                        .iter()
                        .map(|g| self.group_section(g, cx))
                        .collect();
                    let list = if sections.is_empty() {
                        self.note(if view.has_open {
                            "No pull requests match."
                        } else {
                            "No open pull requests."
                        })
                    } else {
                        v_flex().children(sections).into_any_element()
                    };
                    v_flex()
                        .flex_1()
                        .min_h_0()
                        .child(self.filter_bar(view.counts, prefs.quick, cx))
                        .child(panel_scroll_body(
                            "pr-scrollbar",
                            &self.scroll,
                            div()
                                .id("pr-list")
                                .role(gpui::Role::List)
                                .aria_label("Pull requests")
                                .size_full()
                                .overflow_y_scroll()
                                .track_scroll(&self.scroll)
                                .pb_2()
                                .child(list),
                        ))
                        .into_any_element()
                }
            }
        };
        root.child(header)
            .children(notice)
            .child(body)
            .children(self.menu_overlay(cx))
            .into_any_element()
    }
}
