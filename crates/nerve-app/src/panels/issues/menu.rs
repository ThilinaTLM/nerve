//! The context menu of an issue's card.

use gpui::{
    App, ClipboardItem, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Pixels, Point, Render, Window, anchored, deferred, div,
};
use nerve_client::contracts::GithubIssue;
use nerve_ui::components::{ContextMenu, MenuEntry};
use nerve_ui::prelude::*;

use crate::actions::Dismiss;
use crate::hub::Hub;

struct Menu {
    repo: String,
    issue: GithubIssue,
    position: Point<Pixels>,
}

/// The panel embeds it and calls [`IssueMenu::show`]; it draws nothing while
/// closed.
pub(super) struct IssueMenu {
    hub: Entity<Hub>,
    menu: Option<Menu>,
    focus: FocusHandle,
}

impl IssueMenu {
    pub(super) fn new(hub: Entity<Hub>, cx: &mut Context<Self>) -> Self {
        Self {
            hub,
            menu: None,
            focus: cx.focus_handle(),
        }
    }

    pub(super) fn show(
        &mut self,
        repo: String,
        issue: GithubIssue,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.menu = Some(Menu {
            repo,
            issue,
            position,
        });
        cx.notify();
    }

    pub(super) fn close(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            cx.notify();
        }
    }

    fn entries(&self, menu: &Menu) -> Vec<MenuEntry> {
        let copy = |label: &'static str, icon, text: String| {
            MenuEntry::item(label, move |_: &mut Window, cx: &mut App| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
            })
            .icon(icon)
        };
        let (hub, repo, number) = (self.hub.clone(), menu.repo.clone(), menu.issue.number);
        let url = menu.issue.url.clone();
        vec![
            MenuEntry::item("Open issue", move |_, cx| {
                hub.update(cx, |hub, cx| hub.open_issue(&repo, number, cx))
            })
            .icon(IconName::CircleDot),
            MenuEntry::item("Open on GitHub", move |_, cx| {
                crate::markdown::links::open_web(&url, cx)
            })
            .icon(IconName::ExternalLink),
            MenuEntry::Separator,
            copy("Copy link", IconName::Link, menu.issue.url.clone()),
            copy("Copy title", IconName::Copy, menu.issue.title.clone()),
        ]
    }
}

impl Render for IssueMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let Some(menu) = &self.menu else {
            return div();
        };
        let (position, entries) = (menu.position, self.entries(menu));
        if !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        let this = cx.entity().downgrade();
        div().child(
            deferred(
                anchored().position(position).snap_to_window().child(
                    div()
                        .track_focus(&self.focus)
                        .on_action(cx.listener(|this, _: &Dismiss, _, cx| this.close(cx)))
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close(cx)))
                        .child(
                            ContextMenu::new("issue-row-menu", entries)
                                .aria_label("Issue")
                                .on_dismiss(move |_, cx| {
                                    let _ = this.update(cx, |this, cx| this.close(cx));
                                }),
                        ),
                ),
            )
            .with_priority(1),
        )
    }
}
