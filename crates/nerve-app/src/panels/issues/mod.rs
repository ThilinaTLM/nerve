//! The Issues panel: the project's open issues grouped by GitHub repository,
//! with search, quick filters (All, Assigned, Created), the filter menu
//! (labels, sort), a row menu and a card per issue. The list rules and the data
//! live in [`crate::github::issues`], the card in
//! [`crate::git_ui::issue_card`].

mod filters;
mod menu;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement, IntoElement,
    ParentElement, Pixels, Point, Render, ScrollHandle, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Window, div, prelude::FluentBuilder,
};
use nerve_client::contracts::GithubIssue;
use nerve_ui::components::{
    EmptyState, OptionsMenu, SearchField, SegmentOption, SegmentedControl, panel_scroll_body,
    width_probe,
};
use nerve_ui::prelude::*;

use self::menu::IssueMenu;
use crate::git_ui::issue_card::IssueCard;
use crate::github::issues::IssueModel;
use crate::github::issues::filters::{Group, Overview, Preferences, Quick, overview};
use crate::github::overview::Status;
use crate::hub::Hub;
use crate::model::assign;
use crate::notifications::Level;
use crate::shell::dock::DockSide;
use crate::shell::panel::Panel;

/// Below this width in rem, cards leave out what they can.
const NARROW: f32 = 18.;

pub struct IssuesPanel {
    hub: Entity<Hub>,
    model: Entity<IssueModel>,
    search: Entity<TextArea>,
    /// Read from the model when it changes.
    overview: Overview,
    preferences: Preferences,
    refreshing: bool,
    has_repositories: bool,
    has_project: bool,
    filters: Entity<OptionsMenu>,
    menu: Entity<IssueMenu>,
    scroll: ScrollHandle,
    /// By the width last painted.
    narrow: bool,
    /// The notice already sent to the header notifications.
    reported: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl IssuesPanel {
    pub fn new(hub: Entity<Hub>, cx: &mut Context<Self>) -> Self {
        let model = hub.read(cx).issues.clone();
        let search = cx.new(|cx| {
            let mut area = TextArea::new(cx)
                .placeholder("Search repo, title, #number, label, author")
                .single_line(true);
            area.set_intercept_navigation(true);
            area
        });
        let menu = cx.new(|cx| IssueMenu::new(hub.clone(), cx));
        let subscriptions = vec![
            cx.observe(&model, |this, _, cx| this.sync(cx)),
            cx.observe(&hub.read(cx).index.clone(), |this, _, cx| this.sync(cx)),
            cx.subscribe(&search, |this, search, e: &TextAreaEvent, cx| match e {
                TextAreaEvent::Changed => {
                    let query = search.read(cx).text().to_string();
                    this.model.update(cx, |m, cx| m.set_query(&query, cx));
                }
                TextAreaEvent::Navigate(NavKey::Escape) => {
                    search.update(cx, |s, cx| s.clear(cx));
                }
                _ => {}
            }),
        ];
        Self {
            hub,
            model,
            search,
            overview: overview(&[], &Preferences::default(), ""),
            preferences: Preferences::default(),
            refreshing: false,
            has_repositories: false,
            has_project: false,
            filters: Self::filter_menu(cx),
            menu,
            scroll: ScrollHandle::new(),
            narrow: false,
            reported: None,
            _subscriptions: subscriptions,
        }
    }

    /// Takes over what the model has; repaints only when it differs.
    fn sync(&mut self, cx: &mut Context<Self>) {
        let has_project = self.hub.read(cx).selected_project(cx).is_some();
        let (overview, preferences, refreshing, has_repositories) =
            self.model.update(cx, |model, cx| {
                (
                    model.overview(cx),
                    model.preferences(cx),
                    model.is_refreshing(),
                    model.has_repositories(),
                )
            });
        let changed = [
            assign(&mut self.overview, overview),
            assign(&mut self.preferences, preferences),
            assign(&mut self.refreshing, refreshing),
            assign(&mut self.has_repositories, has_repositories),
            assign(&mut self.has_project, has_project),
        ];
        if changed.contains(&true) {
            cx.notify();
        }
        let notice = self.overview.notice.clone();
        if notice != self.reported {
            if let Some(text) = &notice {
                let text = text.clone();
                self.hub
                    .update(cx, |hub, cx| hub.notify(Level::Error, "Issues", text, cx));
            }
            self.reported = notice;
        }
    }

    fn change(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Preferences)) {
        let mut preferences = self.preferences.clone();
        change(&mut preferences);
        self.model
            .update(cx, |model, cx| model.set_preferences(preferences, cx));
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
        let background = cx.theme().colors.element.background;
        let bar = move |width: f32| {
            div()
                .h_3()
                .w(gpui::relative(width))
                .rounded_md()
                .bg(background)
        };
        v_flex()
            .id("issues-loading")
            .role(gpui::Role::Status)
            .aria_label("Loading issues")
            .gap_1p5()
            .px_2()
            .py_0p5()
            .children((0..3).map(|_| {
                v_flex()
                    .gap_1()
                    .px_2p5()
                    .py_2()
                    .child(bar(0.4))
                    .child(bar(0.9))
                    .child(bar(0.3))
            }))
            .into_any_element()
    }

    fn filter_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        const QUICK: [(Quick, &str, &str); 3] = [
            (Quick::All, "all", "All"),
            (Quick::Assigned, "assigned", "Assigned"),
            (Quick::Created, "created", "Created"),
        ];
        let this = cx.entity().downgrade();
        let selected = QUICK.iter().find(|q| q.0 == self.preferences.quick);
        let options = QUICK.iter().zip(self.overview.counts);
        v_flex()
            .flex_none()
            .gap_1p5()
            .px_2()
            .pb_1p5()
            .child(SearchField::new(&self.search))
            .child(
                SegmentedControl::new("issue-quick-filter", "Quick filter")
                    .chips()
                    .size(ControlSize::Small)
                    .options(options.map(|((_, id, label), count)| {
                        SegmentOption::new(*id, format!("{label} {count}"))
                    }))
                    .selected(selected.map(|q| q.1))
                    .on_select(move |id, _, cx| {
                        let Some(quick) = QUICK.iter().find(|q| q.1 == id.as_ref()) else {
                            return;
                        };
                        let _ = this.update(cx, |this, cx| {
                            this.change(cx, |preferences| preferences.quick = quick.0);
                        });
                    }),
            )
            .into_any_element()
    }

    fn card(&self, repository: &str, issue: &GithubIssue) -> IssueCard {
        let number = issue.number;
        let (hub, menu) = (self.hub.clone(), self.menu.clone());
        let (open_repo, menu_repo) = (repository.to_string(), repository.to_string());
        let menu_issue = issue.clone();
        IssueCard::new(format!("issue-{repository}-{number}"), issue.clone())
            .narrow(self.narrow)
            .on_open(move |_, cx| hub.update(cx, |hub, cx| hub.open_issue(&open_repo, number, cx)))
            .on_menu(move |position: Point<Pixels>, _, cx| {
                menu.update(cx, |menu, cx| {
                    menu.show(menu_repo.clone(), menu_issue.clone(), position, cx)
                })
            })
    }

    fn group_section(&self, group: &Group, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let cards = group.issues.iter();
        v_flex()
            .child(
                h_flex()
                    .gap_1p5()
                    .pt_2()
                    .pb_1()
                    .text_role(TextRole::Caption)
                    .text_color(c.text.muted)
                    .child(Icon::new(IconName::GithubMark).size(IconSize::XSmall))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(c.text.default)
                            .child(group.name.clone()),
                    )
                    .child(group.issues.len().to_string()),
            )
            .child(
                v_flex()
                    .gap_1p5()
                    .py_1p5()
                    .children(cards.map(|issue| self.card(&group.repository, issue))),
            )
            .when(group.truncated, |el| {
                el.child(
                    self.note(
                        "The 100 most recently updated are listed. Search to find older ones.",
                    ),
                )
            })
            .into_any_element()
    }

    fn header(&self, ready: bool, cx: &mut Context<Self>) -> AnyElement {
        let matches: usize = self.overview.groups.iter().map(|g| g.issues.len()).sum();
        let hint = match (self.refreshing, &self.overview.viewer) {
            (true, _) => "Refreshing issues".to_string(),
            (false, Some(viewer)) => format!("Refresh issues \u{b7} signed in as {viewer}"),
            (false, None) => "Refresh issues".to_string(),
        };
        let actions = ready.then(|| {
            [
                self.filters.clone().into_any_element(),
                IconButton::new("issues-refresh", IconName::RefreshCw, hint)
                    .size(ControlSize::Medium)
                    .disabled(self.refreshing)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model.update(cx, |model, cx| model.refresh_all(cx))
                    }))
                    .into_any_element(),
            ]
        });
        PanelHeader::new("Issues")
            .when(ready && matches > 0, |h| h.count(matches.to_string()))
            .actions(actions.into_iter().flatten())
            .into_any_element()
    }

    fn list(&self, cx: &mut Context<Self>) -> AnyElement {
        let list = if !self.overview.groups.is_empty() {
            let groups = self.overview.groups.iter();
            v_flex()
                .children(groups.map(|group| self.group_section(group, cx)))
                .into_any_element()
        } else if self.overview.failed {
            self.note("Issues could not be loaded.")
        } else if self.overview.has_open {
            self.note("No issues match.")
        } else {
            self.note("No open issues.")
        };
        v_flex()
            .flex_1()
            .min_h_0()
            .child(self.filter_bar(cx))
            .child(panel_scroll_body(
                "issues-scrollbar",
                &self.scroll,
                div()
                    .id("issues-list")
                    .role(gpui::Role::List)
                    .aria_label("Issues")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .pb_2()
                    .child(list),
            ))
            .into_any_element()
    }
}

impl Panel for IssuesPanel {
    const ID: &'static str = "issues";
    const ICON: IconName = IconName::CircleDot;
    const DEFAULT_SIDE: DockSide = DockSide::Right;

    fn title(&self, _cx: &App) -> SharedString {
        "Issues".into()
    }

    fn on_visibility(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.model
            .update(cx, |model, cx| model.set_panel_visible(visible, cx));
    }
}

impl Render for IssuesPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let this = cx.entity().downgrade();
        let root = v_flex()
            .relative()
            .size_full()
            .key_context("IssuesPanel")
            .child(width_probe(move |width, window, cx| {
                let narrow = width < window.rem_size() * NARROW;
                let _ = this.update(cx, |this, cx| {
                    if assign(&mut this.narrow, narrow) {
                        cx.notify();
                    }
                });
            }));
        if !self.has_project {
            return root.child(self.header(false, cx)).child(EmptyState::new(
                "No project selected.",
                "Use the projects button in the title bar to get started.",
            ));
        }
        let ready = self.has_repositories && self.overview.status == Status::Ready;
        let body = if self.has_repositories {
            match self.overview.status {
                Status::Unavailable => self.note("GitHub CLI (gh) is not installed."),
                Status::Unauthenticated => self.note("Not authenticated. Run `gh auth login`."),
                Status::Loading => self.skeletons(cx),
                Status::Ready => self.list(cx),
            }
        } else {
            self.note("No GitHub repositories in this project.")
        };
        root.child(self.header(ready, cx))
            .child(body)
            .child(self.menu.clone())
    }
}
