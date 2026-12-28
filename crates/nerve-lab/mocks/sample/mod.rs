//! The tracked sample: two ways to show the pull requests that wait for a
//! review. It opens when no mock is named and shows what a mock looks like:
//! this file has the options and the view, `data.rs` the made-up content.
//! Option A is the app's own card, option B is drawn here.

mod data;

use std::collections::HashSet;

use app::PrCard;
use app::contracts::GithubPr;
use nerve_lab::prelude::*;
use nerve_ui::components::DiffStat;

pub fn mock() -> Mock {
    Mock::new("Review queue", Slot::RightDock, build)
        .option("cards", "A: Today's cards")
        .option("rows", "B: One line each")
        .state("normal", "Normal")
        .state("empty", "Empty")
}

fn build(scene: &Scene, _window: &mut Window, cx: &mut App) -> AnyView {
    let rows = scene.option == "rows";
    let prs = match scene.state {
        "empty" => Vec::new(),
        _ => data::pull_requests(),
    };
    cx.new(|_| ReviewQueue {
        rows,
        prs,
        expanded: HashSet::new(),
    })
    .into()
}

struct ReviewQueue {
    rows: bool,
    prs: Vec<GithubPr>,
    /// Numbers of the cards that list their checks.
    expanded: HashSet<i64>,
}

impl ReviewQueue {
    fn card(&self, pr: &GithubPr, cx: &mut Context<Self>) -> AnyElement {
        let number = pr.number;
        let queue = cx.entity();
        PrCard::new(format!("pr-{number}"), pr.clone())
            .expanded(self.expanded.contains(&number))
            .on_toggle_checks(move |_, cx| {
                queue.update(cx, |this, cx| {
                    if !this.expanded.remove(&number) {
                        this.expanded.insert(number);
                    }
                    cx.notify();
                });
            })
            .into_any_element()
    }

    fn row(&self, pr: &GithubPr, cx: &mut Context<Self>) -> AnyElement {
        let hover = cx.theme().colors.ghost.hover;
        h_flex()
            .id(("pr", pr.number as usize))
            .gap_2()
            .px_2()
            .py_1()
            .rounded(radius::MD)
            .hover(move |el| el.bg(hover))
            .child(Label::new(format!("#{}", pr.number)).color(TextColor::Muted))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Label::new(pr.title.clone()).truncate()),
            )
            .child(DiffStat::new(pr.additions, pr.deletions))
            .into_any_element()
    }
}

impl Render for ReviewQueue {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let prs = self.prs.clone();
        let items: Vec<_> = prs
            .iter()
            .map(|pr| {
                if self.rows {
                    self.row(pr, cx)
                } else {
                    self.card(pr, cx)
                }
            })
            .collect();
        v_flex()
            .size_full()
            .child(PanelHeader::new("Review queue").count(prs.len().to_string()))
            .map(|el| {
                if items.is_empty() {
                    el.child(EmptyState::new(
                        "Nothing to review",
                        "Pull requests that ask for your review appear here.",
                    ))
                } else {
                    el.child(
                        v_flex()
                            .px_2()
                            .when(!self.rows, |el| el.gap_2())
                            .children(items),
                    )
                }
            })
    }
}
