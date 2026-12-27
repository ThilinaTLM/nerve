//! `PrMenu`: the context menu of a [`PrCard`](super::pr_card::PrCard), shared
//! by the Pull Requests and Git panels: open, check out, merge
//! (readiness-gated), copy and check details. The merge status is read when
//! the menu opens, as on the web; the menu has no submenus, so Merge is a
//! header with its items. The panel embeds the entity and calls
//! [`PrMenu::show`]; it draws nothing while closed.

use gpui::{
    App, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, Pixels, Point, Render, Subscription, Task, Window, anchored,
    deferred, div,
};
use nerve_client::contracts::{GithubPr, GithubPrCore, GithubPrOverview};
use nerve_ui::components::{Confirm, ConfirmDialog, ContextMenu, MenuEntry};
use nerve_ui::prelude::*;

use super::pr_merge_dialog::PrMergeDialog;
use crate::actions::Dismiss;
use crate::github::merge::{
    Availability, METHODS, Method, allowed_methods, availability, readiness,
};
use crate::github::{PrEvent, PrModel};
use crate::hub::Hub;

/// What the merge menu knows of the PR.
enum MergeInfo {
    Loading,
    Loaded(Box<GithubPrCore>, Box<GithubPrOverview>),
    Failed(String),
}

struct Menu {
    repo: String,
    number: u64,
    position: Point<Pixels>,
    /// The card lists its check runs.
    checks_shown: bool,
    merge: Option<MergeInfo>,
}

/// What the owning panel does for the menu.
pub enum PrMenuEvent {
    ToggleChecks { repo: String, number: u64 },
}

impl EventEmitter<PrMenuEvent> for PrMenu {}

pub struct PrMenu {
    hub: Entity<Hub>,
    model: Entity<PrModel>,
    menu: Option<Menu>,
    focus: FocusHandle,
    /// The merge status read, in flight.
    merge_task: Option<Task<()>>,
    _subscriptions: [Subscription; 2],
}

impl PrMenu {
    pub fn new(hub: Entity<Hub>, cx: &mut Context<Self>) -> Self {
        let model = hub.read(cx).prs.clone();
        let subscriptions = [
            cx.observe(&model, |this, model, cx| {
                let Some(menu) = &this.menu else { return };
                // The PR left the list, or the project changed.
                if model.read(cx).pr(&menu.repo, menu.number).is_none() {
                    this.close(cx);
                } else {
                    cx.notify();
                }
            }),
            cx.subscribe(&model, |this, _, event: &PrEvent, cx| {
                let PrEvent::Changed { .. } = event;
                this.data_changed(cx);
            }),
        ];
        Self {
            hub,
            model,
            menu: None,
            focus: cx.focus_handle(),
            merge_task: None,
            _subscriptions: subscriptions,
        }
    }

    /// Opens the menu of PR `number` of `repo` (its key in the PR model).
    pub fn show(
        &mut self,
        repo: &str,
        number: u64,
        checks_shown: bool,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let pr = self.model.read(cx).pr(repo, number);
        let can_merge = pr.is_some_and(|pr| pr.state == "OPEN" && !pr.is_draft);
        self.menu = Some(Menu {
            repo: repo.to_string(),
            number,
            position,
            checks_shown,
            merge: can_merge.then_some(MergeInfo::Loading),
        });
        self.merge_task = None;
        if can_merge {
            self.load_merge(cx);
        }
        cx.notify();
    }

    /// Mergeability is per viewer and changes often: read it when the menu opens.
    fn load_merge(&mut self, cx: &mut Context<Self>) {
        let Some(menu) = &self.menu else { return };
        let (repo, number) = (menu.repo.clone(), menu.number);
        let task = self
            .model
            .update(cx, |model, cx| model.load_merge_info(&repo, number, cx));
        self.merge_task = Some(cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(menu) = this
                    .menu
                    .as_mut()
                    .filter(|m| m.repo == repo && m.number == number)
                {
                    menu.merge = Some(match result {
                        Ok((core, overview)) => {
                            MergeInfo::Loaded(Box::new(core), Box::new(overview))
                        }
                        Err(message) => MergeInfo::Failed(message),
                    });
                    cx.notify();
                }
            });
        }));
    }

    /// A PR changed while its menu is open: read its mergeability again.
    fn data_changed(&mut self, cx: &mut Context<Self>) {
        if self
            .menu
            .as_ref()
            .is_some_and(|m| matches!(m.merge, Some(MergeInfo::Loaded(..))))
        {
            self.load_merge(cx);
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.menu = None;
        self.merge_task = None;
        cx.notify();
    }

    fn checkout_confirm(&self, pr: &GithubPr, repo: &str, window: &mut Window, cx: &mut App) {
        let (model, repo, number) = (self.model.clone(), repo.to_string(), pr.number as u64);
        ConfirmDialog::open(
            Confirm {
                title: format!("Check out PR #{number}?").into(),
                description: Some(
                    format!(
                        "This switches the primary worktree to {}. Uncommitted changes stay in the working tree.",
                        pr.head_ref_name
                    )
                    .into(),
                ),
                confirm_label: "Check out branch".into(),
                destructive: false,
            },
            move |_, cx| model.update(cx, |m, cx| m.checkout(&repo, number, cx)),
            window,
            cx,
        );
    }

    fn entries(&self, menu: &Menu, pr: &GithubPr, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let this = cx.entity().downgrade();
        let repo = menu.repo.clone();
        let number = menu.number;
        let open = pr.state == "OPEN";
        let model = self.model.read(cx);
        let held = model.checkout_of(&repo, &pr.head_ref_name, cx);
        let checkout_kind = held.as_ref().map(|(kind, _)| *kind);
        let merging = model.is_merging(&repo, number);
        let group_checked_out = model
            .overview()
            .sources
            .iter()
            .any(|s| s.repository == repo && s.checked_out.contains(&pr.head_ref_name));
        let can_checkout = open && !group_checked_out && held.is_none();
        let can_merge = open && !pr.is_draft;
        let mut entries = Vec::new();
        {
            let (this, repo) = (this.clone(), repo.clone());
            entries.push(
                MenuEntry::item("Open pull request", move |_, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.hub
                            .update(cx, |hub, cx| hub.open_pull_request(&repo, number, cx))
                    });
                })
                .icon(IconName::PanelRightOpen),
            );
        }
        {
            let url = pr.url.clone();
            entries.push(
                MenuEntry::item("Open on GitHub", move |_, cx| {
                    crate::markdown::links::open_web(&url, cx)
                })
                .icon(IconName::ExternalLink),
            );
        }
        if can_checkout || can_merge {
            entries.push(MenuEntry::Separator);
        }
        if can_checkout {
            let (this, repo, pr) = (this.clone(), repo.clone(), pr.clone());
            entries.push(
                MenuEntry::item("Check out branch", move |window, cx| {
                    let _ =
                        this.update(cx, |this, cx| this.checkout_confirm(&pr, &repo, window, cx));
                })
                .icon(IconName::ArrowRightLeft),
            );
        }
        if can_merge {
            entries.push(MenuEntry::Header(
                if merging { "Merging\u{2026}" } else { "Merge" }.into(),
            ));
            let (info, status, methods, available) = match &menu.merge {
                Some(MergeInfo::Loaded(core, overview)) => {
                    let available = availability(&readiness(core, overview, pr.checks.status));
                    let methods = allowed_methods(overview);
                    (
                        Some((core.clone(), overview.clone())),
                        available.reason().map(str::to_string),
                        methods,
                        Some(available),
                    )
                }
                Some(MergeInfo::Failed(message)) => (
                    None,
                    Some(format!("Could not check merge status: {message}")),
                    Vec::new(),
                    None,
                ),
                _ => (
                    None,
                    Some("Checking merge status\u{2026}".into()),
                    Vec::new(),
                    None,
                ),
            };
            if let Some(status) = status {
                entries.push(MenuEntry::Header(status.into()));
            }
            let ready = available.as_ref().is_some_and(Availability::is_ready);
            let confirm = |bypass: Option<String>, method: Method| {
                let (this, info) = (this.clone(), info.clone());
                let repo = repo.clone();
                move |window: &mut Window, cx: &mut App| {
                    let Some((core, _)) = info.clone() else {
                        return;
                    };
                    let (this, repo, bypass) = (this.clone(), repo.clone(), bypass.clone());
                    let model = this.upgrade().map(|t| t.read(cx).model.clone());
                    let Some(model) = model else { return };
                    let merge_core = (*core).clone();
                    PrMergeDialog::open(
                        &core,
                        Some(method),
                        bypass.as_deref(),
                        checkout_kind,
                        move |follow_up, _, cx| {
                            model.update(cx, |m, cx| {
                                m.merge(&repo, merge_core.clone(), method, follow_up, cx)
                            })
                        },
                        window,
                        cx,
                    );
                }
            };
            for method in METHODS.into_iter().filter(|m| methods.contains(m)) {
                entries.push(
                    MenuEntry::item(method.label(), confirm(None, method))
                        .disabled(merging || !ready),
                );
            }
            if let Some(available) = &available
                && !available.is_ready()
                && available.bypassable()
                && let Some(first) = METHODS.into_iter().find(|m| methods.contains(m))
            {
                entries.push(
                    MenuEntry::item(
                        "Merge without waiting for requirements",
                        confirm(available.reason().map(str::to_string), first),
                    )
                    .icon(IconName::ShieldAlert)
                    .disabled(merging)
                    .destructive(),
                );
            }
        }
        entries.push(MenuEntry::Separator);
        for (label, icon, text) in [
            ("Copy link", IconName::Link, pr.url.clone()),
            (
                "Copy branch name",
                IconName::GitBranch,
                pr.head_ref_name.clone(),
            ),
            ("Copy title", IconName::Copy, pr.title.clone()),
        ] {
            entries.push(
                MenuEntry::item(label, move |_, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
                })
                .icon(icon),
            );
        }
        if !pr.checks.runs.is_empty() {
            entries.push(MenuEntry::Separator);
            entries.push(
                MenuEntry::item(
                    if menu.checks_shown {
                        "Hide check details"
                    } else {
                        "Show check details"
                    },
                    move |_, cx| {
                        let _ = this.update(cx, |_, cx| {
                            cx.emit(PrMenuEvent::ToggleChecks {
                                repo: repo.clone(),
                                number,
                            })
                        });
                    },
                )
                .icon(IconName::ListChecks),
            );
        }
        entries
    }
}

impl Render for PrMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let Some(menu) = &self.menu else {
            return div();
        };
        let Some(pr) = self.model.read(cx).pr(&menu.repo, menu.number).cloned() else {
            return div();
        };
        let position = menu.position;
        let entries = self.entries(menu, &pr, cx);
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
                            ContextMenu::new("pr-row-menu", entries)
                                .aria_label("Pull request")
                                .on_dismiss(move |_, cx| {
                                    let _ = this.update(cx, |p, cx| p.close(cx));
                                }),
                        ),
                ),
            )
            .with_priority(1),
        )
    }
}
