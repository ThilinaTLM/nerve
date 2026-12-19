//! The window: title bar, two docks of panels around the centre tabs,
//! status bar (docs/design-system.md §1).

use std::collections::HashMap;
use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, CursorStyle, Decorations, DragMoveEvent,
    Entity, FocusHandle, Focusable, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Pixels, Point, Render, ResizeEdge, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, anchored, deferred, div, px, relative, rems,
};
use nerve_client::contracts::ConversationSummaryStatus;
use nerve_ui::components::{ContextMenu, MenuEntry, Picker};
use nerve_ui::prelude::*;
use nerve_ui::style::{
    DEFAULT_REM_SIZE, FONT_SANS, MAX_REM_SIZE, MIN_REM_SIZE, STATUS_BAR_HEIGHT, TAB_BAR_HEIGHT,
};

use crate::actions::*;
use crate::activity::Indicator;
use crate::panels::{
    ConversationsPanel, FilesPanel, GitPanel, LaunchesPanel, NotesPanel, PullRequestsPanel,
    SearchPanel,
};
use crate::shell::dock::{DockSide, Layout};
use crate::shell::panel::PanelHandle;
use crate::store::{Connection, Store};
use crate::tabs::{DraftTab, Tab, TabKey};
use crate::views::composer::Composer;
use crate::views::launchpad::Launchpad;
use crate::views::notifications::Notifications;
use crate::views::transcript::TranscriptView;

/// A panel being dragged by its rail tab.
#[derive(Clone)]
struct DraggedPanel {
    id: &'static str,
    icon: IconName,
    title: SharedString,
}

/// A centre tab being dragged.
#[derive(Clone)]
struct DraggedTab {
    key: TabKey,
    title: SharedString,
}

/// A dock's resize handle being dragged.
#[derive(Clone, Copy)]
struct DraggedHandle(DockSide);

/// What follows the pointer while dragging.
struct DragPreview {
    icon: Option<IconName>,
    title: SharedString,
}

impl Render for DragPreview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_1p5()
            .px_2()
            .h(ControlSize::Medium.height())
            .elevation(Elevation::Elevated, cx)
            .text_role(TextRole::Ui)
            .text_color(cx.theme().colors.text.default)
            .font_family(FONT_SANS)
            .when_some(self.icon, |el, icon| {
                el.child(Icon::new(icon).size(IconSize::Small))
            })
            .child(self.title.clone())
    }
}

struct EmptyView;

impl Render for EmptyView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

#[derive(Clone)]
pub(super) enum MenuKind {
    PanelTab(&'static str),
    HiddenPanels(DockSide),
    /// A project tab in the title bar.
    Project(String),
}

pub struct Workspace {
    pub(super) store: Entity<Store>,
    layout: Layout,
    panels: Vec<Box<dyn PanelHandle>>,
    thread_views: HashMap<String, Entity<TranscriptView>>,
    pub(super) composer: Entity<Composer>,
    /// The empty states: the launchpad, and a draft's hero.
    launchpad: Entity<Launchpad>,
    menu: Option<(MenuKind, Point<Pixels>)>,
    /// A panel is being dragged: hidden docks open as drop targets.
    dragging_panel: bool,
    /// The window is too narrow for docks beside the centre (the web's
    /// compact tier): docks open one at a time as drawers over it.
    compact: bool,
    /// The dock open as a drawer while compact; not persisted.
    drawer: Option<DockSide>,
    focus_handle: FocusHandle,
    pub(super) projects_picker: Entity<Picker>,
    pub(super) projects_open: bool,
    /// The projects picker's search text (for the "Open <path>" row).
    pub(super) project_query: String,
    pub(super) notifications: Entity<Notifications>,
}

impl Workspace {
    pub fn new(store: Entity<Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let panels: Vec<Box<dyn PanelHandle>> = vec![
            Box::new(cx.new(|cx| ConversationsPanel::new(store.clone(), cx))),
            Box::new(cx.new(|_| FilesPanel)),
            Box::new(cx.new(|_| SearchPanel)),
            Box::new(cx.new(|_| LaunchesPanel)),
            Box::new(cx.new(|_| GitPanel)),
            Box::new(cx.new(|_| PullRequestsPanel)),
            Box::new(cx.new(|_| NotesPanel)),
        ];
        let mut layout = Layout::load(cx);
        let registered: Vec<_> = panels.iter().map(|p| (p.id(), p.default_side())).collect();
        layout.reconcile(&registered);
        if let Some(rem) = layout.rem_size {
            window.set_rem_size(px(rem));
        }
        let composer = cx.new(|cx| Composer::new(store.clone(), window, cx));
        crate::views::transcript::install_message_host(store.clone(), composer.downgrade(), cx);
        crate::views::transcript::install_menu_host(store.clone(), composer.downgrade(), cx);
        crate::views::transcript::install_subagent_host(&store, cx);
        cx.observe_in(&store, window, |this, _, window, cx| {
            this.sync_thread_views(window, cx);
            if this.projects_open {
                this.refresh_project_sections(cx);
            }
            cx.notify();
        })
        .detach();
        let launchpad = {
            let (store, composer) = (store.clone(), composer.clone());
            let state = composer.read(cx).state().clone();
            let launchpad_store = store.clone();
            let on_start: crate::views::launchpad::StartHandler =
                Rc::new(move |profile, window, cx| {
                    store.update(cx, |s, cx| s.new_draft(profile, cx));
                    window.focus(&composer.focus_handle(cx), cx);
                });
            cx.new(|cx| Launchpad::new(launchpad_store, state, on_start, window, cx))
        };
        let projects_picker = Self::new_projects_picker(window, cx);
        let notifications = cx.new(|cx| Notifications::new(store.clone(), cx));
        let focus_handle = cx.focus_handle();
        window.focus(&composer.focus_handle(cx), cx);
        Self {
            store,
            layout,
            panels,
            thread_views: HashMap::new(),
            composer,
            launchpad,
            menu: None,
            dragging_panel: false,
            compact: false,
            drawer: None,
            focus_handle,
            projects_picker,
            projects_open: false,
            project_query: String::new(),
            notifications,
        }
    }

    /// One `TranscriptView` per open tab, created lazily and dropped on close.
    fn sync_thread_views(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let threads = self.store.read(cx).threads.clone();
        let open: Vec<String> = threads.iter().map(|t| t.read(cx).id.clone()).collect();
        self.thread_views.retain(|id, _| open.contains(id));
        for thread in threads {
            let id = thread.read(cx).id.clone();
            self.thread_views
                .entry(id)
                .or_insert_with(|| cx.new(|cx| TranscriptView::new(thread, window, cx)));
        }
        // The composer shows the active transcript's "Jump to latest".
        let latest = self
            .store
            .read(cx)
            .tabs
            .active_conversation()
            .and_then(|id| self.thread_views.get(id))
            .map(|view| view.read(cx).latest());
        self.composer
            .update(cx, |composer, cx| composer.set_latest(latest, cx));
    }

    fn panel(&self, id: &str) -> Option<&dyn PanelHandle> {
        self.panels
            .iter()
            .find(|p| p.id() == id)
            .map(|p| p.as_ref())
    }

    fn update_layout(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Layout)) {
        f(&mut self.layout);
        self.layout.save(cx);
        cx.notify();
    }

    fn toggle_dock(&mut self, side: DockSide, cx: &mut Context<Self>) {
        if self.compact {
            let has_panels = !self.layout.dock(side).panels.is_empty();
            self.drawer = (self.drawer != Some(side) && has_panels).then_some(side);
            cx.notify();
            return;
        }
        self.update_layout(cx, |l| {
            let dock = l.dock_mut(side);
            dock.open = !dock.visible() && !dock.panels.is_empty();
        });
    }

    fn zoom(&mut self, delta: Option<f32>, window: &mut Window, cx: &mut Context<Self>) {
        let current = f32::from(window.rem_size());
        let next = match delta {
            Some(d) => (current + d).clamp(MIN_REM_SIZE, MAX_REM_SIZE),
            None => DEFAULT_REM_SIZE,
        };
        window.set_rem_size(px(next));
        self.update_layout(cx, |l| {
            l.rem_size = (next != DEFAULT_REM_SIZE).then_some(next)
        });
    }

    pub(super) fn open_menu(
        &mut self,
        kind: MenuKind,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.menu = Some((kind, position));
        cx.notify();
    }

    fn close_menu(&mut self, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            cx.notify();
        }
    }

    // ---------- docks ----------

    /// The dock open as a drawer while compact: over the centre, elevated,
    /// closed by Escape, a click outside or its toggle.
    fn drawer(&self, dragging_panel: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let side = self.drawer.filter(|_| self.compact && !dragging_panel)?;
        let dock = self.dock(side, false, cx);
        Some(
            div()
                .id("dock-drawer")
                .absolute()
                .top_0()
                .bottom_0()
                .map(|el| match side {
                    DockSide::Left => el.left_0(),
                    DockSide::Right => el.right_0(),
                })
                .max_w(relative(0.9))
                .flex()
                .elevation(Elevation::Modal, cx)
                .occlude()
                .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    if this.drawer.take().is_some() {
                        cx.notify();
                    }
                }))
                .child(dock)
                .into_any_element(),
        )
    }

    fn dock(&self, side: DockSide, dragging_panel: bool, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let mut state = self.layout.dock(side).clone();
        // A drawer shows its dock whatever the stored open state.
        if self.compact && self.drawer == Some(side) && !state.panels.is_empty() {
            state.open = true;
        }
        let state = &state;
        if !state.visible() && !dragging_panel {
            return div().into_any_element();
        }
        let size = if state.visible() {
            rems(state.size)
        } else {
            rems(3.)
        };
        let active = state.active.clone();
        let tabs: Vec<AnyElement> = state
            .panels
            .iter()
            .enumerate()
            .filter_map(|(ix, id)| self.panel(id).map(|p| (ix, p)))
            .map(|(ix, p)| self.rail_tab(side, ix, p, active.as_deref() == Some(p.id()), cx))
            .collect();
        let accent = c.text.accent;
        let drop_bg = c.drop_target;
        let body = match active.as_deref().and_then(|id| self.panel(id)) {
            Some(panel) if state.visible() => div()
                .flex_1()
                .min_h_0()
                .child(panel.view())
                .into_any_element(),
            _ => div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .p_1()
                .child(
                    Label::new("Drop here")
                        .role(TextRole::Caption)
                        .color(TextColor::Muted),
                )
                .into_any_element(),
        };
        let has_hidden = !self.layout.hidden.is_empty();
        let line = c.border.default;
        let rail = h_flex()
            .flex_none()
            .h(TAB_BAR_HEIGHT)
            .items_stretch()
            .bg(c.surface.chrome_track)
            .id(SharedString::from(format!("rail-{}", side.label())))
            .role(Role::TabList)
            .aria_label(format!("{} dock", side.label()))
            .children(tabs)
            .child(
                div()
                    .id(SharedString::from(format!("rail-end-{}", side.label())))
                    .flex_1()
                    .border_b_1()
                    .border_color(line)
                    .drag_over::<DraggedPanel>(move |s, _, _, _| {
                        s.border_l_2().border_color(accent)
                    })
                    .on_drop(cx.listener(move |this, d: &DraggedPanel, _, cx| {
                        cx.stop_propagation();
                        this.update_layout(cx, |l| l.move_panel(d.id, side, None));
                    })),
            )
            .when(has_hidden && state.visible(), |el| {
                el.child(
                    h_flex().px_0p5().border_b_1().border_color(line).child(
                        IconButton::new(
                            SharedString::from(format!("show-hidden-{}", side.label())),
                            IconName::Plus,
                            "Show hidden panel",
                        )
                        .on_click(cx.listener(
                            move |this, e: &ClickEvent, _, cx| {
                                this.open_menu(MenuKind::HiddenPanels(side), e.position(), cx)
                            },
                        )),
                    ),
                )
            });

        let handle = div()
            .id(SharedString::from(format!("dock-handle-{}", side.label())))
            .absolute()
            // The left dock's handle straddles its border, mostly outside, so
            // it never covers the dock's scrollbar lane on that edge. The
            // right dock's handle sits on its inner edge, away from the
            // transcript's lane.
            .map(|el| match side {
                DockSide::Left => el.top_0().bottom_0().right(px(-4.)).w(px(5.)),
                DockSide::Right => el.top_0().bottom_0().left_0().w(px(5.)),
            })
            .cursor(CursorStyle::ResizeLeftRight)
            .hover(move |s| s.bg(accent.opacity(0.5)))
            .on_drag(DraggedHandle(side), |_, _, _, cx| cx.new(|_| EmptyView))
            .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                if e.click_count() >= 2 {
                    this.update_layout(cx, |l| l.dock_mut(side).size = side.default_size());
                }
            }));

        div()
            .id(SharedString::from(format!("dock-{}", side.label())))
            .relative()
            .flex_none()
            .v_flex()
            .bg(c.surface.chrome)
            .border_color(c.border.default)
            .map(|el| match side {
                DockSide::Left => el.w(size).h_full().border_r_1(),
                DockSide::Right => el.w(size).h_full().border_l_1(),
            })
            .drag_over::<DraggedPanel>(move |s, _, _, _| s.bg(drop_bg))
            .on_drop(cx.listener(move |this, d: &DraggedPanel, _, cx| {
                this.update_layout(cx, |l| l.move_panel(d.id, side, None));
            }))
            .child(rail)
            .child(body)
            .when(state.visible(), |el| el.child(deferred(handle)))
            .into_any_element()
    }

    fn rail_tab(
        &self,
        side: DockSide,
        index: usize,
        panel: &dyn PanelHandle,
        active: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = cx.theme().colors.clone();
        let id = panel.id();
        let title = panel.title(cx);
        let badge = panel.badge(cx);
        let accent = c.text.accent;
        let dragged = DraggedPanel {
            id,
            icon: panel.icon(),
            title: title.clone(),
        };
        div()
            .id(SharedString::from(format!("panel-tab-{id}")))
            .role(Role::Tab)
            .aria_label(title.clone())
            .aria_selected(active)
            .tab_index(0)
            .relative()
            .w(TAB_BAR_HEIGHT)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .focus_visible(|s| s.border_1().border_color(c.border.focused))
            .child(Icon::new(panel.icon()).color(if active {
                TextColor::Default
            } else {
                TextColor::Muted
            }))
            // The active tab is the panel's surface filling the track: side
            // hairlines, an accent top rule, no bottom line.
            .map(|el| {
                if active {
                    el.bg(c.surface.chrome)
                        .border_x_1()
                        .border_color(c.border.default)
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .right_0()
                                .h(px(2.))
                                .bg(accent),
                        )
                } else {
                    el.border_b_1()
                        .border_color(c.border.default)
                        .hover(|s| s.bg(c.ghost.hover))
                }
            })
            .when(badge, |el| {
                el.child(
                    div()
                        .absolute()
                        .top_1()
                        .right(rems(0.1875))
                        .size(rems(0.375))
                        .rounded_full()
                        .bg(c.warning.fg),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.update_layout(cx, |l| l.dock_mut(side).active = Some(id.to_string()));
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    this.open_menu(MenuKind::PanelTab(id), e.position, cx)
                }),
            )
            .on_drag(dragged, {
                let this = cx.entity().downgrade();
                move |d, _, _, cx| {
                    let _ = this.update(cx, |w, cx| {
                        w.dragging_panel = true;
                        cx.notify();
                    });
                    cx.new(|_| DragPreview {
                        icon: Some(d.icon),
                        title: d.title.clone(),
                    })
                }
            })
            .drag_over::<DraggedPanel>(move |s, _, _, _| s.border_l_2().border_color(accent))
            .on_drop(cx.listener(move |this, d: &DraggedPanel, _, cx| {
                cx.stop_propagation();
                this.update_layout(cx, |l| l.move_panel(d.id, side, Some(index)));
            }))
            .into_any_element()
    }

    // ---------- centre ----------

    fn tab_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let store = self.store.read(cx);
        let active = store.tabs.active().cloned();
        let tabs: Vec<CentreTab> = store
            .tabs
            .items()
            .iter()
            .map(|tab| match tab {
                Tab::Conversation(id) => {
                    let summary = store.summary(id);
                    CentreTab {
                        key: tab.key(),
                        title: summary
                            .map(|s| s.title.clone())
                            .unwrap_or_else(|| "Conversation".into())
                            .into(),
                        indicator: summary
                            .map(|s| store.indicator(s))
                            .unwrap_or(Indicator::Idle),
                        tooltip: None,
                        unsaved: false,
                    }
                }
                Tab::Draft(draft) => CentreTab {
                    key: tab.key(),
                    title: DRAFT_TITLE.into(),
                    indicator: Indicator::Idle,
                    tooltip: Some(draft_tooltip(store, draft).into()),
                    unsaved: draft.has_text,
                },
            })
            .collect();
        let accent = c.text.accent;
        let line = c.border.default;
        let mut bar = h_flex()
            .id("tab-bar")
            .role(Role::TabList)
            .aria_label("Open conversations")
            .flex_none()
            .h(TAB_BAR_HEIGHT)
            .items_stretch()
            .bg(c.surface.chrome_track)
            .overflow_x_scroll();
        for (ix, tab) in tabs.into_iter().enumerate() {
            let selected = active.as_ref() == Some(&tab.key);
            bar = bar.child(self.centre_tab(ix, tab, selected, cx));
        }
        bar.child(
            div()
                .id("tab-bar-end")
                .flex_1()
                .border_b_1()
                .border_color(line)
                .drag_over::<DraggedTab>(move |s, _, _, _| s.border_l_2().border_color(accent))
                .on_drop(cx.listener(|this, d: &DraggedTab, _, cx| {
                    let end = this.store.read(cx).tabs.items().len();
                    this.store.update(cx, |s, cx| s.move_tab(&d.key, end, cx));
                })),
        )
        .child(
            h_flex().px_1().border_b_1().border_color(line).child(
                IconButton::new("tab-new", IconName::Plus, "New chat").on_click(|_, window, cx| {
                    window.dispatch_action(Box::new(NewConversation), cx)
                }),
            ),
        )
    }

    fn centre_tab(
        &self,
        ix: usize,
        tab: CentreTab,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = cx.theme().colors.clone();
        let accent = c.text.accent;
        let CentreTab {
            key,
            title,
            indicator,
            tooltip,
            unsaved,
        } = tab;
        let slug = match &key {
            TabKey::Conversation(id) | TabKey::Draft(id) => id.clone(),
        };
        let close_key = key.clone();
        let close = tab_close(
            SharedString::from(format!("tab-close-{slug}")),
            format!("Close {title}"),
            &c,
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.store.update(cx, |s, cx| s.close_tab(&close_key, cx));
        }))
        .into_any_element();
        let open_key = key.clone();
        let middle_key = key.clone();
        let drag = DraggedTab {
            key: key.clone(),
            title: title.clone(),
        };
        let is_draft = matches!(key, TabKey::Draft(_));
        tab_shell(
            SharedString::from(format!("tab-{slug}")),
            title,
            selected,
            &c,
            indicator.glyph(),
            unsaved.then(|| {
                // The web's `.draft-dot`: the draft holds unsent text.
                div()
                    .flex_none()
                    .mr_1()
                    .size(rems(0.32))
                    .rounded_full()
                    .bg(c.text.accent)
                    .into_any_element()
            }),
            close,
        )
        .when_some(tooltip, |el, text| el.tooltip(Tooltip::text(text)))
        .on_click(cx.listener(move |this, _, window, cx| {
            this.store.update(cx, |s, cx| s.activate_tab(&open_key, cx));
            window.focus(&this.composer.focus_handle(cx), cx);
        }))
        .on_mouse_down(
            MouseButton::Middle,
            cx.listener(move |this, _, _, cx| {
                this.store.update(cx, |s, cx| s.close_tab(&middle_key, cx));
            }),
        )
        .on_drag(drag, move |d, _, _, cx| {
            cx.new(|_| DragPreview {
                icon: Some(if is_draft {
                    IconName::Pencil
                } else {
                    IconName::MessageSquare
                }),
                title: d.title.clone(),
            })
        })
        .drag_over::<DraggedTab>(move |s, _, _, _| s.border_l_2().border_color(accent))
        .on_drop(cx.listener(move |this, d: &DraggedTab, _, cx| {
            this.store.update(cx, |s, cx| s.move_tab(&d.key, ix, cx));
        }))
        .into_any_element()
    }

    /// Opens a new draft in the selected project, focused.
    fn new_conversation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.store.update(cx, |s, cx| s.new_draft(None, cx));
        window.focus(&self.composer.focus_handle(cx), cx);
    }

    fn centre(&self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let store = self.store.read(cx);
        let connected = store.connection == Connection::Connected;
        let no_tabs = store.tabs.active().is_none();
        let content = if connected && (no_tabs || store.tabs.active_draft().is_some()) {
            self.launchpad.clone().into_any_element()
        } else {
            match store
                .tabs
                .active_conversation()
                .and_then(|id| self.thread_views.get(id))
            {
                Some(view) => div()
                    .flex_1()
                    .min_h_0()
                    .child(view.clone())
                    .into_any_element(),
                None => self.empty_state(cx).into_any_element(),
            }
        };
        let show_composer = !no_tabs;
        v_flex().flex_1().min_w_0().h_full().child(
            v_flex()
                .flex_1()
                .min_h_0()
                .bg(c.surface.editor)
                .child(self.tab_bar(cx))
                .child(content)
                .when(show_composer, |el| el.child(self.composer.clone())),
        )
    }

    /// What the centre says when it cannot show a conversation: the
    /// connection state, or nothing while a tab's view is being built.
    fn empty_state(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let store = self.store.read(cx);
        let (title, detail) = match &store.connection {
            Connection::Connecting | Connection::Disconnected(_) if store.daemon_exit.is_some() => {
                (
                    "The Nerve daemon stopped",
                    store.daemon_exit.clone().unwrap_or_default(),
                )
            }
            Connection::Connecting => ("Connecting to Nerve", "Waiting for the daemon".to_string()),
            Connection::Disconnected(reason) => ("Nerve is offline", reason.clone()),
            Connection::Connected => return div().flex_1().into_any_element(),
        };
        v_flex()
            .flex_1()
            .items_center()
            .justify_center()
            .gap_1()
            .px_6()
            .child(Label::new(title).role(TextRole::Heading))
            .child(Label::new(detail).color(TextColor::Muted))
            .into_any_element()
    }

    // ---------- status bar ----------

    fn status_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let fork = fork_status(&self.store, cx);
        let store = self.store.read(cx);
        let (tone, label) = match &store.connection {
            Connection::Connected => (Tone::Success, "Connected"),
            Connection::Connecting => (Tone::Warning, "Connecting"),
            Connection::Disconnected(_) => (Tone::Destructive, "Offline"),
        };
        let needs_you = store
            .conversations
            .values()
            .flatten()
            .filter(|c| c.pending_input.is_some())
            .count();
        let running = store
            .conversations
            .values()
            .flatten()
            .filter(|c| c.status == ConversationSummaryStatus::Running)
            .count();
        h_flex()
            .id("status-bar")
            .flex_none()
            .h(STATUS_BAR_HEIGHT)
            .px_1()
            .gap_1()
            .bg(c.surface.chrome)
            .border_t_1()
            .border_color(c.border.default)
            .text_role(TextRole::Caption)
            .when(running > 0, |el| {
                el.child(
                    h_flex()
                        .gap_1()
                        .px_1p5()
                        .child(Spinner::new().size(IconSize::XSmall).color(Tone::Info))
                        .child(
                            Label::new(format!("{running} running"))
                                .role(TextRole::Caption)
                                .color(TextColor::Muted),
                        ),
                )
            })
            .children(fork)
            .when(needs_you > 0, |el| {
                el.child(
                    Button::new("status-needs-you", format!("{needs_you} need you"))
                        .icon(IconName::Bell)
                        .size(ControlSize::Compact)
                        .style(ButtonStyle::Tinted(Tone::Warning)),
                )
            })
            .child(div().flex_1())
            .child(
                h_flex()
                    .gap_1p5()
                    .px_1p5()
                    .child(StatusDot::new(tone))
                    .child(
                        Label::new(label)
                            .role(TextRole::Caption)
                            .color(TextColor::Muted),
                    ),
            )
            .child(
                IconButton::new("toggle-left", IconName::PanelLeft, "Toggle left panel")
                    .size(ControlSize::Compact)
                    .selected(self.layout.left.visible())
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_dock(DockSide::Left, cx))),
            )
            .child(
                IconButton::new("toggle-right", IconName::PanelRight, "Toggle right panel")
                    .size(ControlSize::Compact)
                    .selected(self.layout.right.visible())
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_dock(DockSide::Right, cx))),
            )
    }

    // ---------- overlays ----------

    fn menu_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (kind, position) = self.menu.clone()?;
        let this = cx.entity().downgrade();
        let entries: Vec<MenuEntry> = match kind {
            MenuKind::PanelTab(id) => {
                let side = self.layout.side_of(id)?;
                let dock = self.layout.dock(side);
                let ix = dock.panels.iter().position(|p| p == id)?;
                let last = dock.panels.len() - 1;
                let title = self.panel(id).map(|p| p.title(cx)).unwrap_or_default();
                let act = |f: Box<dyn Fn(&mut Layout)>| {
                    let this = this.clone();
                    move |_: &mut Window, cx: &mut App| {
                        let _ = this.update(cx, |w, cx| w.update_layout(cx, |l| f(l)));
                    }
                };
                let mut entries = Vec::new();
                for (to, icon, label) in [
                    (DockSide::Left, IconName::PanelLeft, "Move to left panel"),
                    (DockSide::Right, IconName::PanelRight, "Move to right panel"),
                ] {
                    entries.push(
                        MenuEntry::item(label, act(Box::new(move |l| l.move_panel(id, to, None))))
                            .icon(icon)
                            .disabled(to == side),
                    );
                }
                entries.push(MenuEntry::Separator);
                entries.push(
                    MenuEntry::item("Move left", act(Box::new(move |l| l.shift_panel(id, -1))))
                        .icon(IconName::ArrowLeft)
                        .disabled(ix == 0),
                );
                entries.push(
                    MenuEntry::item("Move right", act(Box::new(move |l| l.shift_panel(id, 1))))
                        .icon(IconName::ArrowRight)
                        .disabled(ix == last),
                );
                entries.push(MenuEntry::Separator);
                entries.push(
                    MenuEntry::item(
                        format!("Hide \u{201c}{title}\u{201d}"),
                        act(Box::new(move |l| l.hide_panel(id))),
                    )
                    .icon(IconName::EyeOff),
                );
                entries
            }
            MenuKind::HiddenPanels(side) => {
                let mut entries = vec![MenuEntry::Header("Show panel".into())];
                for id in self.layout.hidden.clone() {
                    let Some(panel) = self.panel(&id) else {
                        continue;
                    };
                    let pid = panel.id();
                    let this = this.clone();
                    entries.push(
                        MenuEntry::item(panel.title(cx), move |_, cx| {
                            let _ = this.update(cx, |w, cx| {
                                w.update_layout(cx, |l| l.move_panel(pid, side, None))
                            });
                        })
                        .icon(panel.icon()),
                    );
                }
                entries
            }
            MenuKind::Project(project_id) => {
                let store = self.store.read(cx);
                let directory = store.project(&project_id)?.directory.clone();
                let select = {
                    let store = self.store.clone();
                    let id = project_id.clone();
                    let composer = self.composer.clone();
                    move |window: &mut Window, cx: &mut App| {
                        store.update(cx, |s, cx| {
                            s.select_project(id.clone(), cx);
                            s.new_draft(None, cx);
                        });
                        window.focus(&composer.focus_handle(cx), cx);
                    }
                };
                vec![
                    MenuEntry::item("New conversation", select).icon(IconName::Plus),
                    MenuEntry::item("Copy path", move |_, cx| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(directory.clone()))
                    })
                    .icon(IconName::Copy),
                ]
            }
        };
        let dismiss = this.clone();
        Some(
            deferred(
                anchored().position(position).snap_to_window().child(
                    div()
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_menu(cx)))
                        .child(ContextMenu::new("menu", entries).on_dismiss(move |_, cx| {
                            let _ = dismiss.update(cx, |w, cx| w.close_menu(cx));
                        })),
                ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }
}

/// Forks in flight ("Forking conversation…"), then a fork that finished
/// while its source was out of view, offered to open. The web shows both as
/// toasts; this app has none (design-system.md), so the status bar carries
/// the progress, as it does for runs.
fn fork_status(store: &Entity<Store>, cx: &mut Context<Workspace>) -> Option<AnyElement> {
    let store = store.read(cx);
    if !store.forking.is_empty() {
        return Some(
            h_flex()
                .id("status-forking")
                .role(Role::Status)
                .gap_1()
                .px_1p5()
                .child(Spinner::new().size(IconSize::XSmall).color(Tone::Info))
                .child(
                    Label::new("Forking conversation…")
                        .role(TextRole::Caption)
                        .color(TextColor::Muted),
                )
                .into_any_element(),
        );
    }
    let (_, title) = store.forked.as_ref()?;
    let label = format!("Forked to «{title}»");
    Some(
        Button::new("status-forked", label)
            .icon(IconName::GitFork)
            .size(ControlSize::Compact)
            .style(ButtonStyle::Tinted(Tone::Success))
            .on_click(cx.listener(|this, _, window, cx| {
                this.store.update(cx, |s, cx| s.open_forked(cx));
                window.focus(&this.composer.focus_handle(cx), cx);
            }))
            .into_any_element(),
    )
}

/// Centre tab width; long titles truncate.
const TAB_WIDTH: gpui::Rems = rems(11.5);
/// Window width (rem) below which docks open as drawers: the web's compact
/// tier (`max-width: 1023px`).
const COMPACT_WIDTH_REM: f32 = 64.;

/// The frame shared by conversation tabs and the draft tab (the Electron
/// editor tab): status glyph, title, close. The active tab is the editor
/// surface filling the track (accent top rule, no bottom line); the others
/// are muted until hovered.
fn tab_shell(
    id: impl Into<SharedString>,
    title: SharedString,
    selected: bool,
    c: &nerve_ui::theme::Colors,
    glyph: AnyElement,
    badge: Option<AnyElement>,
    close: AnyElement,
) -> gpui::Stateful<gpui::Div> {
    let id: SharedString = id.into();
    let hover = c.ghost.hover;
    let hover_fg = c.text.default;
    let focus = c.border.focused;
    div()
        .id(id)
        .role(Role::Tab)
        .aria_label(title.clone())
        .aria_selected(selected)
        .tab_index(0)
        .relative()
        .flex_none()
        .w(TAB_WIDTH)
        .h_flex()
        .border_r_1()
        .border_color(c.border.variant)
        .text_role(TextRole::Ui)
        .cursor_pointer()
        .map(|el| {
            if selected {
                el.bg(c.surface.editor).text_color(c.text.default).child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(px(2.))
                        .bg(c.text.accent),
                )
            } else {
                el.border_b_1()
                    .text_color(c.text.muted)
                    .hover(move |s| s.bg(hover).text_color(hover_fg))
            }
        })
        .focus_visible(move |s| s.border_1().border_color(focus))
        .child(
            div()
                .flex_none()
                .w(rems(1.375))
                .pl_1p5()
                .flex()
                .items_center()
                .justify_center()
                .child(glyph),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .px_1()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .child(title),
        )
        .children(badge)
        .child(close)
}

const DRAFT_TITLE: &str = "New Conversation";

/// A tab of the centre strip, ready to draw.
struct CentreTab {
    key: TabKey,
    title: SharedString,
    indicator: Indicator,
    tooltip: Option<SharedString>,
    /// A draft with unsent text.
    unsaved: bool,
}

fn draft_tooltip(store: &Store, draft: &DraftTab) -> String {
    let project = store
        .project(&draft.project_id)
        .map(|p| p.name.as_str())
        .unwrap_or("Unknown project");
    format!("{DRAFT_TITLE} · {project} · created on first send")
}

/// A tab's close button: the full tab height, dimmed until hovered, red on hover.
fn tab_close(
    id: impl Into<SharedString>,
    name: impl Into<SharedString>,
    c: &nerve_ui::theme::Colors,
) -> gpui::Stateful<gpui::Div> {
    let danger = cx_status_destructive(c);
    div()
        .id(id.into())
        .role(Role::Button)
        .aria_label(name.into())
        .flex_none()
        .w(rems(1.375))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .opacity(0.62)
        .hover(move |s| s.opacity(1.).bg(danger.0).text_color(danger.1))
        .child(
            Icon::new(IconName::X)
                .size(IconSize::Small)
                .color(TextColor::Default),
        )
}

/// (background, foreground) of the destructive tint.
fn cx_status_destructive(c: &nerve_ui::theme::Colors) -> (gpui::Hsla, gpui::Hsla) {
    (c.destructive.background, c.destructive.fg)
}

/// Invisible strips on the window edges that start a resize (client-side
/// decorations only; the window manager does it otherwise).
fn resize_edges(window: &Window) -> Option<AnyElement> {
    let Decorations::Client { tiling } = window.window_decorations() else {
        return None;
    };
    if window.is_maximized() || tiling.is_tiled() {
        return None;
    }
    let t = px(4.);
    let k = px(10.);
    let edge = |id: &'static str, edge: ResizeEdge, cursor: CursorStyle| {
        div().id(id).absolute().cursor(cursor).on_mouse_down(
            MouseButton::Left,
            move |_, window, cx| {
                cx.stop_propagation();
                window.start_window_resize(edge);
            },
        )
    };
    Some(
        div()
            .absolute()
            .inset_0()
            .child(
                edge("edge-top", ResizeEdge::Top, CursorStyle::ResizeUpDown)
                    .top_0()
                    .left(k)
                    .right(k)
                    .h(t),
            )
            .child(
                edge("edge-bottom", ResizeEdge::Bottom, CursorStyle::ResizeUpDown)
                    .bottom_0()
                    .left(k)
                    .right(k)
                    .h(t),
            )
            .child(
                edge("edge-left", ResizeEdge::Left, CursorStyle::ResizeLeftRight)
                    .left_0()
                    .top(k)
                    .bottom(k)
                    .w(t),
            )
            .child(
                edge(
                    "edge-right",
                    ResizeEdge::Right,
                    CursorStyle::ResizeLeftRight,
                )
                .right_0()
                .top(k)
                .bottom(k)
                .w(t),
            )
            .child(
                edge(
                    "edge-tl",
                    ResizeEdge::TopLeft,
                    CursorStyle::ResizeUpLeftDownRight,
                )
                .top_0()
                .left_0()
                .size(k),
            )
            .child(
                edge(
                    "edge-tr",
                    ResizeEdge::TopRight,
                    CursorStyle::ResizeUpRightDownLeft,
                )
                .top_0()
                .right_0()
                .size(k),
            )
            .child(
                edge(
                    "edge-bl",
                    ResizeEdge::BottomLeft,
                    CursorStyle::ResizeUpRightDownLeft,
                )
                .bottom_0()
                .left_0()
                .size(k),
            )
            .child(
                edge(
                    "edge-br",
                    ResizeEdge::BottomRight,
                    CursorStyle::ResizeUpLeftDownRight,
                )
                .bottom_0()
                .right_0()
                .size(k),
            )
            .into_any_element(),
    )
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        if !cx.has_active_drag() {
            self.dragging_panel = false;
        }
        // Below the web's compact width the docks leave the row and open
        // one at a time as drawers over the centre.
        let width = window.viewport_size().width / window.rem_size();
        self.compact = width < COMPACT_WIDTH_REM;
        if !self.compact {
            self.drawer = None;
        }
        // Keep shortcuts working after focus is dropped (e.g. a menu closed).
        if window.focused(cx).is_none() {
            window.focus(&self.focus_handle, cx);
        }
        let dragging_panel = self.dragging_panel;
        let menu = self.menu_overlay(cx);
        div()
            .id("workspace")
            .key_context("Workspace")
            .track_focus(&self.focus_handle)
            .relative()
            .size_full()
            .v_flex()
            .font_family(FONT_SANS)
            .bg(c.surface.chrome)
            .text_color(c.text.default)
            .text_role(TextRole::Ui)
            .on_action(cx.listener(|this, _: &NewConversation, window, cx| {
                this.new_conversation(window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusComposer, window, cx| {
                window.focus(&this.composer.focus_handle(cx), cx);
            }))
            .on_action(cx.listener(|this, _: &CloseTab, _, cx| {
                this.store.update(cx, |s, cx| s.close_active_tab(cx));
            }))
            .on_action(
                cx.listener(|this, _: &ToggleLeftDock, _, cx| this.toggle_dock(DockSide::Left, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ToggleRightDock, _, cx| {
                    this.toggle_dock(DockSide::Right, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ZoomIn, window, cx| this.zoom(Some(1.), window, cx)))
            .on_action(
                cx.listener(|this, _: &ZoomOut, window, cx| this.zoom(Some(-1.), window, cx)),
            )
            .on_action(cx.listener(|this, _: &ZoomReset, window, cx| this.zoom(None, window, cx)))
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrevious, window, cx| window.focus_prev(cx))
            .on_action(cx.listener(|this, _: &Dismiss, _, cx| {
                if this.menu.is_none() && this.drawer.take().is_some() {
                    cx.notify();
                }
                this.close_menu(cx)
            }))
            .on_drag_move(
                cx.listener(move |this, e: &DragMoveEvent<DraggedHandle>, window, cx| {
                    let side = e.drag(cx).0;
                    let rem = f32::from(window.rem_size());
                    let pos = e.event.position;
                    let b = e.bounds;
                    let px_size = match side {
                        DockSide::Left => pos.x - b.left(),
                        DockSide::Right => b.right() - pos.x,
                    };
                    let (min, max) = side.limits();
                    let size = (f32::from(px_size) / rem).clamp(min, max);
                    this.layout.dock_mut(side).size = size;
                    cx.notify();
                }),
            )
            .on_drop(cx.listener(|this, _: &DraggedHandle, _, cx| {
                this.layout.save(cx);
                cx.notify();
            }))
            .child(self.title_bar(window, cx))
            .child(
                h_flex()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .when(!self.compact || dragging_panel, |el| {
                        el.child(self.dock(DockSide::Left, dragging_panel, cx))
                    })
                    .child(self.centre(window, cx))
                    .when(!self.compact || dragging_panel, |el| {
                        el.child(self.dock(DockSide::Right, dragging_panel, cx))
                    })
                    .children(self.drawer(dragging_panel, cx)),
            )
            .child(self.status_bar(cx))
            .children(menu)
            .children(nerve_ui::prelude::ModalLayer::render(window, cx))
            .children(resize_edges(window))
    }
}
