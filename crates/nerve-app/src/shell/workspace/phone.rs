//! The phone layout: one page at a time instead of docks and tabs
//! (`docs/ui/mobile-wireframe.html`). It shows the same tabs, panels and composer
//! as the desktop layout, under a header of its own.
//!
//! This is the one place that knows the covered edges of the window: header,
//! page and composer are laid out inside [`safe_area`], and only backgrounds
//! reach further. Pages add no padding for a notch or the keyboard.

mod nav;
mod turn;

use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, Context, DispatchPhase, Entity, FocusHandle, Focusable,
    FontWeight, HitboxBehavior, InteractiveElement, IntoElement, ParentElement, Pixels, Point,
    Render, ScrollEvent, SharedString, StatefulInteractiveElement, StyleRefinement, Styled,
    Subscription, Window, canvas, div, prelude::FluentBuilder, px, rems,
};
use nerve_client::contracts::ConversationUpdateParamsPatch;
use nerve_ui::components::{ModalLayer, ModalOptions};
use nerve_ui::phone::{self, TOUCH_TARGET, is_phone, keyboard_open, safe_area};
use nerve_ui::prelude::*;
use nerve_ui::press::{CardColors, Fade, press_card};
use nerve_ui::style::{DEFAULT_REM_SIZE, radius};

pub use self::nav::{Page, Root, Work};
use self::turn::{Shown, Turn, TurnKind};
use super::{MenuKind, Workspace};
use crate::conversation_list::{last_prompt_at, plain_title, relative_time};
use crate::panels::conversation_dialogs::{RenameEvent, RenameForm};
use crate::panels::conversations::conversation_entries;
use crate::panels::{
    ConversationsPanel, FilesPanel, GitPanel, IssuesPanel, LaunchesPanel, NotesPanel,
    PullRequestsPanel,
};
use crate::shell::panel::Panel as _;
use crate::tabs::TabKey;
use crate::views::launchpad::ProjectAvatar;
use crate::views::phone::{Inbox, LOGO, PhoneSettings, Projects};
use crate::views::transcript::answer::AnswerPanel;

/// The interface is drawn this much larger, for reading at arm's length and
/// tapping.
const PHONE_REM_SIZE: f32 = 17.;
const HEADER_HEIGHT: Pixels = px(52.);
const TAB_BAR_HEIGHT: Pixels = px(56.);
/// How much of the other tab is there from the start.
const SWAP_FROM: f32 = 0.35;
const NEW_BUTTON_FADE: Duration = Duration::from_millis(160);

/// The phone layout's own menus.
#[derive(Clone)]
pub enum PhoneMenu {
    Conversation(String),
    /// Where to start a conversation.
    New,
    Servers,
}

#[derive(Default)]
pub struct Phone {
    /// The window has the phone layout.
    pub on: bool,
    nav: nav::Nav,
    /// [`Tabs::opened`](crate::tabs::Tabs::opened) as last followed.
    opened: u64,
    inbox: Option<Entity<Inbox>>,
    projects: Option<Entity<Projects>>,
    settings: Option<Entity<PhoneSettings>>,
    /// Of the conversation on screen.
    answer: Option<(Entity<AnswerPanel>, Subscription)>,
    /// What the last frame showed, and the change to it while that is drawn.
    shown: Option<Shown>,
    turn: Option<Turn>,
    /// The New button, which makes room for the list while that scrolls down.
    new_button: Option<Fade>,
    /// The keyboard has been open since the composer was focused.
    keyboard: bool,
}

impl Phone {
    /// The panel on screen, if a page shows one.
    pub fn panel(&self) -> Option<&'static str> {
        match self.nav.top()? {
            Page::Project(_) => Some(ConversationsPanel::ID),
            Page::Work(_, part) => Some(panel_of(*part)),
            _ => None,
        }
    }
}

fn panel_of(part: Work) -> &'static str {
    match part {
        Work::Changes => GitPanel::ID,
        Work::Files => FilesPanel::ID,
        Work::PullRequests => PullRequestsPanel::ID,
        Work::Issues => IssuesPanel::ID,
        Work::Launches => LaunchesPanel::ID,
        Work::Notes => NotesPanel::ID,
    }
}

const WORK: [(Work, &str, &str); 6] = [
    (Work::Changes, "changes", "Changes"),
    (Work::Files, "files", "Files"),
    (Work::PullRequests, "prs", "PRs"),
    (Work::Issues, "issues", "Issues"),
    (Work::Launches, "launches", "Launches"),
    (Work::Notes, "notes", "Notes"),
];

fn work_icon(part: Work) -> IconName {
    match part {
        Work::Changes => IconName::Diff,
        Work::Files => IconName::FolderTree,
        Work::PullRequests => IconName::GitPullRequest,
        Work::Issues => IconName::CircleDot,
        Work::Launches => IconName::Terminal,
        Work::Notes => IconName::NotebookPen,
    }
}

impl Workspace {
    /// Follows the window's width; called when the workspace renders.
    pub(super) fn phone_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let on = is_phone(window);
        phone::settle_sheets(window);
        if on == self.phone.on {
            return;
        }
        self.phone.on = on;
        self.phone.shown = None;
        phone::set_touch_sizes(on);
        if self.layout.rem_size.is_none() {
            window.set_rem_size(px(if on { PHONE_REM_SIZE } else { DEFAULT_REM_SIZE }));
        }
        self.phone.opened = self.hub.read(cx).tabs(cx).opened();
        // Cached views have the other layout's sizes, and models cannot
        // change while this one is drawn.
        cx.defer_in(window, |this, window, cx| {
            this.phone_shown(cx);
            window.refresh();
        });
    }

    /// The tabs changed: shows a tab that was opened, by whatever opened it.
    pub(super) fn phone_tabs_changed(&mut self, cx: &mut Context<Self>) {
        if !self.phone.on {
            return;
        }
        let hub = self.hub.read(cx);
        let tabs = hub.tabs(cx);
        let Some(project) = hub.selected_project(cx).map(str::to_string) else {
            return;
        };
        let nav = &mut self.phone.nav;
        let mut changed =
            nav.sync_tabs(&project, |key| tabs.position(key).is_some(), tabs.active());
        if self.phone.opened != tabs.opened() {
            self.phone.opened = tabs.opened();
            if let Some(key) = tabs.active() {
                nav.open(Page::Tab(project, key.clone()));
                changed = true;
            }
        }
        if changed {
            self.phone_shown(cx);
        }
    }

    pub(super) fn phone_projects_changed(&mut self, cx: &mut Context<Self>) {
        let index = self.hub.read(cx).index.read(cx);
        // Empty while (re)connecting.
        if self.phone.on
            && !index.projects().is_empty()
            && self
                .phone
                .nav
                .retain_projects(|id| index.project(id).is_some())
        {
            self.phone_shown(cx);
        }
    }

    /// The page changed: the hub follows it.
    fn phone_shown(&mut self, cx: &mut Context<Self>) {
        let top = self
            .phone
            .on
            .then(|| self.phone.nav.top().cloned())
            .flatten();
        self.hub.update(cx, |hub, cx| {
            if let Some(project) = top.as_ref().and_then(Page::project)
                && hub.selected_project(cx) != Some(project)
            {
                hub.select_project(project.to_string(), cx);
            }
            if let Some(Page::Tab(_, key)) = &top
                && hub.tabs(cx).active() != Some(key)
            {
                hub.activate_tab(key, cx);
            }
            hub.set_tab_covered(self.phone.on && !matches!(top, Some(Page::Tab(..))), cx);
        });
        phone::set_pages(if self.phone.on {
            self.phone.nav.depth()
        } else {
            0
        });
        cx.notify();
    }

    pub fn phone_open(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.phone.nav.open(page);
        self.phone_moved(window, cx);
    }

    /// Shows the project that a folder was opened as.
    pub(super) fn phone_folder_opened(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.phone.on {
            self.phone_open(Page::Project(id.to_string()), window, cx);
        }
    }

    /// Back by `pages`, closing tabs that are quick to open again.
    pub fn phone_back(&mut self, pages: usize, window: &mut Window, cx: &mut Context<Self>) {
        let mut close = Vec::new();
        for _ in 0..pages {
            if let Some(Page::Tab(_, key)) = self.phone.nav.back()
                && !matches!(key, TabKey::Conversation(_) | TabKey::Draft(_))
                && !self.hub.read(cx).is_file_dirty(&key, cx)
            {
                close.push(key);
            }
        }
        if !close.is_empty() {
            self.hub
                .update(cx, |hub, cx| hub.close_tabs_now(&close, cx));
        }
        self.phone_moved(window, cx);
    }

    pub fn set_phone_text_size(&mut self, rem: f32, window: &mut Window, cx: &mut Context<Self>) {
        self.set_rem_size(rem, window, cx);
        // Also when it is the desktop's default, which is not the phone's.
        self.update_layout(cx, |l| l.rem_size = Some(rem));
    }

    fn phone_moved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A focus left on the previous page would keep the keyboard open.
        window.focus(&self.focus_handle, cx);
        self.menu = None;
        self.phone.new_button = None;
        self.phone_shown(cx);
    }

    pub fn phone_menu(
        &mut self,
        menu: PhoneMenu,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_menu(MenuKind::Phone(menu), at, window, cx);
    }

    fn phone_new_draft(&mut self, project: String, cx: &mut Context<Self>) {
        self.hub.update(cx, |hub, cx| {
            hub.select_project(project, cx);
            hub.new_draft(None, cx);
        });
    }

    pub(super) fn phone_entries(
        &self,
        menu: PhoneMenu,
        cx: &mut Context<Self>,
    ) -> Option<Vec<MenuEntry>> {
        let this = cx.weak_entity();
        let hub = self.hub.read(cx);
        Some(match menu {
            PhoneMenu::Conversation(id) => {
                let conv = hub.summary(&id, cx)?.clone();
                let project = hub.project(&conv.project_id, cx)?;
                let go = {
                    let (this, id) = (this.clone(), project.id.clone());
                    move |window: &mut Window, cx: &mut App| {
                        let _ = this.update(cx, |this, cx| {
                            this.phone_open(Page::Project(id.clone()), window, cx)
                        });
                    }
                };
                let rename = {
                    let (hub, conv) = (self.hub.clone(), conv.clone());
                    move |window: &mut Window, cx: &mut App| {
                        rename_dialog(&hub, &conv.id, &conv.title, window, cx)
                    }
                };
                let mut entries = vec![MenuEntry::Header(plain_title(&conv.title).into())];
                entries.extend(conversation_entries(&self.hub, &conv, rename));
                entries.push(
                    MenuEntry::item(format!("Go to {}", project.name), go)
                        .icon(IconName::ArrowRight),
                );
                entries
            }
            PhoneMenu::New => {
                let mut entries = vec![MenuEntry::Header("New conversation in".into())];
                let index = hub.index.read(cx);
                for item in index.items(cx) {
                    let last = (index.conversations(&item.project.id, cx).iter())
                        .map(last_prompt_at)
                        .max()
                        .map(relative_time)
                        .unwrap_or_default();
                    let place = crate::projects::place_label(&item.project.directory, index.home());
                    let (this, id) = (this.clone(), item.project.id.clone());
                    let logo = ProjectAvatar::new(id.clone(), item.label.clone(), LOGO);
                    let start = move |_: &mut Window, cx: &mut App| {
                        let _ = this.update(cx, |this, cx| this.phone_new_draft(id.clone(), cx));
                    };
                    entries.push(
                        MenuEntry::item(item.label.clone(), start)
                            .leading(logo)
                            .card(place, last),
                    );
                }
                entries.push(MenuEntry::Separator);
                let open = move |window: &mut Window, cx: &mut App| {
                    let _ = this.update(cx, |this, cx| this.prompt_open_folder(window, cx));
                };
                // As wide as the logos, so that the labels line up.
                let icon = h_flex()
                    .flex_none()
                    .size(LOGO)
                    .justify_center()
                    .child(Icon::new(IconName::FolderOpen).color(TextColor::Muted));
                entries.push(
                    MenuEntry::item("Open another folder", open)
                        .leading(icon)
                        .pinned(),
                );
                entries
            }
            PhoneMenu::Servers => {
                let mut entries = vec![MenuEntry::Header("Servers".into())];
                for server in crate::servers::known(cx) {
                    let origin = server.origin.clone();
                    entries.push(
                        MenuEntry::item(server.name(), move |_, cx| {
                            crate::servers::switch(&origin, cx)
                        })
                        .radio(server.current),
                    );
                }
                if crate::servers::can_add() {
                    entries.push(MenuEntry::Separator);
                    entries.push(
                        MenuEntry::item("Add server", |_, cx| crate::servers::add(cx))
                            .icon(IconName::Plus),
                    );
                }
                entries
            }
        })
    }

    // ---------- drawing ----------

    pub(super) fn phone_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let now = Shown {
            page: self.phone.nav.top().cloned(),
            root: self.phone.nav.root,
            depth: self.phone.nav.depth(),
        };
        if self.phone.shown.as_ref() != Some(&now) {
            let before = self.phone.shown.replace(now.clone());
            self.phone.turn = before.and_then(|before| Turn::new(before, &now));
        }
        let time = cx.background_executor().now();
        let step = match &mut self.phone.turn {
            Some(turn) if !cx.reduce_motion() => turn.step(time),
            _ => None,
        };
        let Some((kind, level)) = step else {
            self.phone.turn = None;
            return self.phone_layer(&now, px(0.), 1., window, cx);
        };
        window.request_animation_frame();
        if kind == TurnKind::Swap {
            // Not from nothing, which would flash.
            let fade = SWAP_FROM + (1. - SWAP_FROM) * level;
            return self.phone_layer(&now, px(0.), fade, window, cx);
        }
        let before = (self.phone.turn.as_ref())
            .map(|turn| turn.from.clone())
            .filter(|before| self.phone_can_draw(before, &now, cx));
        let width = window.viewport_size().width;
        // How far the page on top is from its place, and the one below, which
        // moves less.
        let away = match kind {
            TurnKind::Forward => 1. - level,
            _ => level,
        };
        let (over, under) = (width * away, width * (-0.25 * (1. - away)));
        let (now_at, before_at) = match kind {
            TurnKind::Forward => (over, under),
            _ => (under, over),
        };
        let now = self.phone_layer(&now, now_at, 1., window, cx);
        let before = before.map(|page| self.phone_layer(&page, before_at, 1., window, cx));
        let shade = div().absolute().inset_0().bg(cx
            .theme()
            .colors
            .scrim
            .opacity(0.6 * (1. - away)));
        // Nothing on the page that goes can be tapped any more.
        let shield = div().absolute().inset_0().occlude();
        let pages = div().relative().size_full().overflow_hidden().bg(cx
            .theme()
            .colors
            .surface
            .editor);
        match kind {
            TurnKind::Forward => pages.children(before).child(shade).child(shield).child(now),
            _ => pages.child(now).child(shade).children(before).child(shield),
        }
        .into_any_element()
    }

    /// Whether `page`, which was on screen before `now`, can still be drawn
    /// beside it: both need views of their own, and a tab is drawn only while
    /// it is the active one.
    fn phone_can_draw(&self, page: &Shown, now: &Shown, cx: &App) -> bool {
        if page.kind() == now.kind() {
            return false;
        }
        let hub = self.hub.read(cx);
        let Some(top) = &page.page else { return true };
        if top
            .project()
            .is_some_and(|id| hub.selected_project(cx) != Some(id))
        {
            return false;
        }
        match top {
            Page::Tab(_, key) => hub.tabs(cx).active() == Some(key),
            _ => true,
        }
    }

    /// A page with its header and footer, `left` of its place. `fade` is how
    /// much of what a tab shows is there.
    fn phone_layer(
        &mut self,
        shown: &Shown,
        left: Pixels,
        fade: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            // Element states are kept by this name, moving or not.
            .id(shown.kind())
            .absolute()
            .top_0()
            .left(left)
            .size_full()
            .child(self.phone_layer_content(shown, fade, window, cx))
            .into_any_element()
    }

    fn phone_layer_content(
        &mut self,
        shown: &Shown,
        fade: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = cx.theme().colors.clone();
        let safe = safe_area(window);
        let page = shown.page.clone();
        let (header, body, footer) = match &page {
            None => self.phone_root(shown.root, fade, window, cx),
            Some(Page::Settings) => {
                let settings = self
                    .phone
                    .settings
                    .get_or_insert_with(|| {
                        let this = cx.weak_entity();
                        cx.new(|cx| PhoneSettings::new(this, window, cx))
                    })
                    .clone();
                let version = self.hub.read(cx).connection.read(cx).status();
                let version = version.map(|s| format!("Nerve v{}", s.version).into());
                (
                    self.phone_header("Settings".into(), version, Vec::new(), cx),
                    cached_fill(settings, window).into_any_element(),
                    None,
                )
            }
            Some(Page::Status) => {
                let blocks = self.status_bar.read(cx).phone_status(cx);
                let body = div()
                    .id("phone-status")
                    .size_full()
                    .overflow_y_scroll()
                    .children(blocks);
                (
                    self.phone_header("Status".into(), None, Vec::new(), cx),
                    body.into_any_element(),
                    None,
                )
            }
            Some(Page::Project(id)) => self.phone_project(id, window, cx),
            Some(Page::Work(id, part)) => self.phone_work(id, *part, fade, window, cx),
            Some(Page::Tab(project, key)) => self.phone_tab(project, key, window, cx),
        };
        let strip = match &page {
            None => c.surface.chrome,
            // The composer or the answer panel, down to the screen's edge.
            Some(Page::Tab(..)) if footer.is_some() => c.surface.card,
            Some(_) => c.surface.editor,
        };
        v_flex()
            .size_full()
            .min_h_0()
            .bg(c.surface.editor)
            .child(
                div()
                    .flex_none()
                    .w_full()
                    .pt(safe.top)
                    .pl(safe.left)
                    .pr(safe.right)
                    .bg(c.surface.chrome)
                    .border_b_1()
                    .border_color(c.border.default)
                    .child(header),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .v_flex()
                    .pl(safe.left)
                    .pr(safe.right)
                    .child(body),
            )
            .children(footer.map(|footer| {
                div()
                    .flex_none()
                    .w_full()
                    .pl(safe.left)
                    .pr(safe.right)
                    .bg(strip)
                    .child(footer)
            }))
            // Under the home indicator, or behind the keyboard.
            .child(div().flex_none().w_full().h(safe.bottom).bg(strip))
            .into_any_element()
    }

    /// A page's header: Back, the title with a line below it, and buttons.
    fn phone_header(
        &self,
        title: SharedString,
        detail: Option<SharedString>,
        buttons: Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        h_flex()
            .h(HEADER_HEIGHT)
            .w_full()
            .px_1()
            .gap_1()
            .child(
                IconButton::new("phone-back", IconName::ChevronLeft, "Back")
                    .size(ControlSize::Large)
                    .icon_size(IconSize::Large)
                    .on_click(cx.listener(|this, _, window, cx| this.phone_back(1, window, cx))),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(Label::new(title).weight(FontWeight::MEDIUM).truncate())
                    .children(detail.map(|detail| {
                        Label::new(detail)
                            .role(TextRole::Caption)
                            .color(TextColor::Muted)
                            .truncate()
                    })),
            )
            .children(buttons)
            .into_any_element()
    }

    fn phone_root(
        &mut self,
        root: Root,
        fade: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, AnyElement, Option<AnyElement>) {
        let this = cx.weak_entity();
        let hub = self.hub.clone();
        let server = crate::servers::known(cx)
            .into_iter()
            .find(|server| server.current);
        let header =
            h_flex()
                // The server's name keeps clear of the line below it.
                .h(HEADER_HEIGHT + px(6.))
                .pb_1p5()
                .w_full()
                .pl_4()
                .pr_1()
                .gap_1()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            Label::new(match root {
                                Root::Inbox => "Inbox",
                                Root::Projects => "Projects",
                            })
                            .role(TextRole::Heading),
                        )
                        .children(server.map(|server| self.phone_server(&server.name(), cx))),
                )
                .child(
                    IconButton::new("phone-status-button", IconName::Activity, "Status")
                        .size(ControlSize::Large)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.phone_open(Page::Status, window, cx)
                        })),
                )
                .child(
                    IconButton::new("phone-settings", IconName::Settings, "Settings")
                        .size(ControlSize::Large)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.phone_open(Page::Settings, window, cx)
                        })),
                )
                .into_any_element();
        let body = match root {
            Root::Inbox => {
                let view = self
                    .phone
                    .inbox
                    .get_or_insert_with(|| cx.new(|cx| Inbox::new(hub, this, cx)))
                    .clone();
                cached_fill(view, window).into_any_element()
            }
            Root::Projects => {
                let view = self
                    .phone
                    .projects
                    .get_or_insert_with(|| cx.new(|cx| Projects::new(hub, this, cx)))
                    .clone();
                cached_fill(view, window).into_any_element()
            }
        };
        let body = v_flex()
            .size_full()
            .children(self.phone_banner(cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(div().size_full().opacity(fade).child(body))
                    .child(self.phone_scroll_watch(cx))
                    .children(self.phone_new_button(None, window, cx)),
            )
            .into_any_element();
        let bar = (!keyboard_open(window)).then(|| self.phone_tab_bar(root, cx));
        (header, body, bar)
    }

    /// A provider near its limit, or the daemon gone: taps open the details.
    fn phone_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (tone, message) = self.status_bar.read(cx).phone_banner(cx)?;
        let status = cx.theme().status(tone);
        let banner = h_flex()
            .id("phone-banner")
            .role(gpui::Role::Button)
            .flex_none()
            .w_full()
            .min_h(TOUCH_TARGET)
            .px_3()
            .gap_2()
            .bg(status.background)
            .child(
                Icon::new(IconName::TriangleAlert)
                    .size(IconSize::Small)
                    .color(TextColor::Status(tone)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Label::new(message).truncate()),
            )
            .child(
                Label::new("Details")
                    .role(TextRole::Caption)
                    .color(TextColor::Muted),
            )
            .on_click(cx.listener(|this, _, window, cx| this.phone_open(Page::Status, window, cx)));
        Some(banner.into_any_element())
    }

    /// Opens a settings page as a screen over the phone's settings.
    pub fn phone_open_settings(&mut self, page: &'static str, cx: &mut Context<Self>) {
        self.hub.update(cx, |hub, cx| {
            hub.open_settings(crate::settings_target::SettingsTarget::page(page), cx)
        });
    }

    /// The server in use, under the title where a long address has room.
    fn phone_server(&self, name: &str, cx: &mut Context<Self>) -> AnyElement {
        h_flex()
            .id("phone-server")
            .role(gpui::Role::Button)
            .aria_label(SharedString::from(format!("Server {name}")))
            .max_w_full()
            .min_w_0()
            .gap_1()
            .cursor_pointer()
            .child(
                div().min_w_0().child(
                    Label::new(name.to_string())
                        .role(TextRole::Caption)
                        .color(TextColor::Muted)
                        .truncate(),
                ),
            )
            .child(
                Icon::new(IconName::ChevronDown)
                    .size(IconSize::XSmall)
                    .color(TextColor::Muted),
            )
            .on_click(cx.listener(|this, _, window, cx| {
                this.phone_menu(PhoneMenu::Servers, Point::default(), window, cx)
            }))
            .into_any_element()
    }

    /// Hides the New button while the list beside this scrolls down, and brings
    /// it back once it scrolls up. Add it after the list.
    fn phone_scroll_watch(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.weak_entity();
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                    // A list at its end keeps the event, see `RubberBand`.
                    if phase != DispatchPhase::Bubble || !hitbox.should_handle_scroll(window) {
                        return;
                    }
                    let by = event.delta.pixel_delta(px(20.)).y;
                    // Less is a finger that rests.
                    if by.abs() < px(1.5) {
                        return;
                    }
                    let _ = this.update(cx, |this, cx| {
                        let now = cx.background_executor().now();
                        let fade = this.phone.new_button.get_or_insert_with(|| {
                            Fade::new(true, NEW_BUTTON_FADE, NEW_BUTTON_FADE, now)
                        });
                        if fade.set(by > px(0.), now) {
                            cx.notify();
                        }
                    });
                });
            },
        )
        .absolute()
        .inset_0()
    }

    /// Starts a conversation in `project`, or asks in which.
    fn phone_new_button(
        &self,
        project: Option<String>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let level = match &self.phone.new_button {
            Some(fade) => fade.level(window, cx),
            None => 1.,
        };
        if level == 0. {
            return None;
        }
        let button = div()
            .absolute()
            .right_4()
            .bottom(px(16. - 24. * (1. - level)))
            .opacity(level)
            .rounded(radius::MD)
            .shadow_lg()
            // The list below must not take the tap too.
            .occlude()
            .child(
                Button::new("phone-new", "New")
                    .icon(IconName::Plus)
                    .style(ButtonStyle::Solid)
                    .size(ControlSize::Large)
                    .on_click(cx.listener(move |this, _, window, cx| match &project {
                        Some(project) => this.phone_new_draft(project.clone(), cx),
                        None => this.phone_menu(PhoneMenu::New, Point::default(), window, cx),
                    })),
            );
        Some(button.into_any_element())
    }

    fn phone_tab_bar(&self, root: Root, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let waiting = self.phone_waiting(cx);
        let entry = |to: Root, id, label: &'static str, icon, badge: usize| {
            let on = to == root;
            let color = if on {
                TextColor::Accent
            } else {
                TextColor::Muted
            };
            div()
                .id(id)
                .role(gpui::Role::Tab)
                .aria_label(if badge > 0 {
                    SharedString::from(format!("{label}, {badge} waiting for you"))
                } else {
                    label.into()
                })
                .aria_selected(on)
                .flex_1()
                .h_full()
                .v_flex()
                .items_center()
                .justify_center()
                .gap_0p5()
                .cursor_pointer()
                .child(
                    div()
                        .relative()
                        .child(Icon::new(icon).size(IconSize::Large).color(color))
                        .when(badge > 0, |el| {
                            el.child(
                                div()
                                    .absolute()
                                    .left(px(14.))
                                    .top(px(-6.))
                                    .min_w(px(18.))
                                    .px_1()
                                    .rounded_full()
                                    .bg(c.warning.fg)
                                    .text_color(c.surface.editor)
                                    .text_center()
                                    .text_size(rems(0.7))
                                    .line_height(px(18.))
                                    .child(badge.to_string()),
                            )
                        }),
                )
                .child(Label::new(label).role(TextRole::Caption).color(color))
        };
        h_flex()
            .flex_none()
            .w_full()
            .h(TAB_BAR_HEIGHT)
            .bg(c.surface.chrome)
            .border_t_1()
            .border_color(c.border.default)
            .child(
                entry(
                    Root::Inbox,
                    "phone-inbox",
                    "Inbox",
                    IconName::Inbox,
                    waiting,
                )
                .on_click(cx.listener(|this, _, _, cx| this.phone_root_selected(Root::Inbox, cx))),
            )
            .child(
                entry(
                    Root::Projects,
                    "phone-projects",
                    "Projects",
                    IconName::FolderTree,
                    0,
                )
                .on_click(
                    cx.listener(|this, _, _, cx| this.phone_root_selected(Root::Projects, cx)),
                ),
            )
            .into_any_element()
    }

    fn phone_root_selected(&mut self, root: Root, cx: &mut Context<Self>) {
        self.phone.nav.select_root(root);
        self.phone.new_button = None;
        self.phone_shown(cx);
    }

    fn phone_waiting(&self, cx: &App) -> usize {
        let hub = self.hub.read(cx);
        hub.index
            .read(cx)
            .all_conversations(cx)
            .filter(|c| crate::views::phone::waits(c))
            .count()
    }

    /// The branch of the selected project and how many files changed.
    fn phone_git(&self, cx: &App) -> (Option<String>, u64) {
        let git = self.hub.read(cx).git.read(cx);
        let Some(snapshot) = git.snapshot() else {
            return (None, 0);
        };
        let branch = snapshot
            .summaries
            .first()
            .and_then(|repo| repo.current_branch.clone());
        let changes = snapshot
            .summaries
            .iter()
            .map(|repo| repo.change_count)
            .sum();
        (branch, changes)
    }

    fn phone_project(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, AnyElement, Option<AnyElement>) {
        let hub = self.hub.read(cx);
        let (name, directory) = hub
            .project(id, cx)
            .map(|p| (p.name.clone(), p.directory.clone()))
            .unwrap_or_default();
        let label = crate::projects::place_label(&directory, hub.index.read(cx).home());
        let (branch, changes) = self.phone_git(cx);
        let detail = match branch {
            Some(branch) => format!("{branch} \u{b7} {label}"),
            None => label,
        };
        let header = self.phone_header(name.into(), Some(detail.into()), Vec::new(), cx);
        let list = cached_fill(self.conversations_panel.clone(), window);
        let body = v_flex()
            .relative()
            .size_full()
            .child(self.phone_work_tiles(id, None, changes, cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .px_3()
                    .child(list)
                    .child(self.phone_scroll_watch(cx)),
            )
            .children(self.phone_new_button(Some(id.to_string()), window, cx))
            .into_any_element();
        (header, body, None)
    }

    /// The ways into the parts of a project's work, of which `current` is
    /// shown. They are in the same place on the project's page and on theirs.
    fn phone_work_tiles(
        &self,
        id: &str,
        current: Option<Work>,
        changes: u64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tiles = WORK.map(|(part, id_, label)| {
            let page = Page::Work(id.to_string(), part);
            let badge = (part == Work::Changes && changes > 0).then_some(changes);
            let on = current == Some(part);
            work_tile(id_, part, label, badge, on, cx).on_click(cx.listener(
                move |this, _, window, cx| {
                    if current.is_some() {
                        this.phone.nav.replace(page.clone());
                        this.phone_shown(cx);
                    } else {
                        this.phone_open(page.clone(), window, cx);
                    }
                },
            ))
        });
        // Two rows of three: six in one row have no room for a label.
        div()
            .grid()
            .grid_cols(3)
            .flex_none()
            .w_full()
            .px_4()
            .pt_3()
            .pb_2()
            .gap_2()
            .children(tiles)
            .into_any_element()
    }

    fn phone_work(
        &mut self,
        id: &str,
        part: Work,
        fade: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, AnyElement, Option<AnyElement>) {
        let hub = self.hub.read(cx);
        let name = hub.project(id, cx).map(|p| p.name.clone());
        let (branch, changes) = self.phone_git(cx);
        let header = self.phone_header(
            name.unwrap_or_default().into(),
            branch.map(Into::into),
            Vec::new(),
            cx,
        );
        let panel = self
            .panel(panel_of(part))
            .map(|panel| cached_view(panel.view(), StyleRefinement::default().size_full(), window));
        let body = v_flex()
            .size_full()
            .child(self.phone_work_tiles(id, Some(part), changes, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .px_2()
                    .opacity(fade)
                    .children(panel),
            )
            .into_any_element();
        (header, body, None)
    }

    fn phone_tab(
        &mut self,
        project: &str,
        key: &TabKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, AnyElement, Option<AnyElement>) {
        let tab = self.centre_tabs(cx).into_iter().find(|tab| tab.key == *key);
        let (title, toggle, tooltip) = tab
            .map(|tab| (tab.title, tab.toggle, tab.tooltip))
            .unwrap_or_default();
        let name = self
            .hub
            .read(cx)
            .project(project, cx)
            .map(|p| p.name.clone())
            .unwrap_or_default();
        let (branch, changes) = self.phone_git(cx);
        let chat = matches!(key, TabKey::Conversation(_) | TabKey::Draft(_));
        let detail = match (chat, tooltip, branch) {
            (false, Some(tooltip), _) => tooltip,
            (_, _, Some(branch)) => format!("{name} \u{b7} {branch}").into(),
            _ => name.into(),
        };
        let mut buttons = Vec::new();
        if let Some(toggle) = toggle {
            let key = key.clone();
            buttons.push(
                IconButton::new("phone-file-mode", toggle.icon, toggle.label)
                    .size(ControlSize::Large)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.toggle_file_display(&key, window, cx)
                    }))
                    .into_any_element(),
            );
        }
        if chat && changes > 0 {
            let page = Page::Work(project.to_string(), Work::Changes);
            buttons.push(
                ButtonLike::new("phone-changes", changes_label(changes))
                    .style(ButtonStyle::Filled)
                    .child(
                        Icon::new(IconName::Diff)
                            .size(IconSize::Small)
                            .color(TextColor::Status(Tone::Warning)),
                    )
                    .child(changes.to_string())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.phone_open(page.clone(), window, cx)
                    }))
                    .into_any_element(),
            );
        }
        if let TabKey::Conversation(id) = key {
            let id = id.clone();
            buttons.push(
                IconButton::new("phone-menu", IconName::Ellipsis, "Conversation menu")
                    .size(ControlSize::Large)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let menu = PhoneMenu::Conversation(id.clone());
                        this.phone_menu(menu, Point::default(), window, cx)
                    }))
                    .into_any_element(),
            );
        }
        let title = match key {
            // The line below names the conversation.
            TabKey::History(_) => "History".into(),
            _ => plain_title(&title),
        };
        let header = self.phone_header(title.into(), Some(detail), buttons, cx);
        let (content, composer) = self.tab_content(window, cx);
        let body = v_flex().size_full().child(content).into_any_element();
        let footer = composer.then(|| self.phone_dock(window, cx));
        (header, body, footer)
    }

    /// The composer, or what the conversation on screen waits for.
    fn phone_dock(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // Android closes the keyboard without taking the focus away.
        let focused = self.composer.read(cx).typing(window, cx);
        self.phone.keyboard = focused && (self.phone.keyboard || keyboard_open(window));
        let typing = focused && (!self.phone.keyboard || keyboard_open(window));

        let hub = self.hub.read(cx);
        let conversation = hub
            .viewed_conversation(cx)
            .and_then(|id| hub.conversation(id, cx));
        let Some(conversation) = conversation else {
            self.phone.answer = None;
            return self.composer.clone().into_any_element();
        };
        let kept = (self.phone.answer.take())
            .filter(|(panel, _)| panel.read(cx).conversation() == &conversation);
        let (panel, observe) = kept.unwrap_or_else(|| {
            let panel = cx.new(|cx| AnswerPanel::new(conversation, cx));
            let observe = cx.observe(&panel, |_, _, cx| cx.notify());
            (panel, observe)
        });
        let place = panel.update(cx, |panel, _| panel.place(typing));
        self.phone.answer = Some((panel.clone(), observe));
        v_flex()
            .w_full()
            .flex_none()
            .children(place.map(|_| panel))
            .when(place != Some(true), |el| el.child(self.composer.clone()))
            .into_any_element()
    }
}

/// A way into one part of a project's work.
fn work_tile(
    id: &'static str,
    part: Work,
    label: &'static str,
    badge: Option<u64>,
    on: bool,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    let c = &cx.theme().colors;
    let colors = CardColors {
        background: match on {
            true => c.surface.card.blend(c.text.accent.opacity(0.14)),
            false => c.surface.card,
        },
        border: match on {
            true => c.text.accent.opacity(0.6),
            false => c.border.variant,
        },
    };
    let name = match badge {
        Some(changes) => changes_label(changes).into(),
        None => SharedString::from(label),
    };
    h_flex()
        .id(SharedString::from(format!("phone-tile-{id}")))
        .role(gpui::Role::Button)
        .aria_label(name)
        .aria_selected(on)
        .relative()
        .min_w_0()
        .h(rems(2.5))
        .px_2()
        .gap_1p5()
        .justify_center()
        .cursor_pointer()
        .child(press_card(colors, px(8.)))
        .child(
            Icon::new(work_icon(part))
                .size(IconSize::Large)
                .color(match (on, badge) {
                    (true, _) => TextColor::Accent,
                    (_, Some(_)) => TextColor::Status(Tone::Warning),
                    _ => TextColor::Muted,
                }),
        )
        .child(Label::new(label).role(TextRole::Caption))
        .children(badge.map(|changes| {
            Label::new(changes.to_string())
                .role(TextRole::Caption)
                .color(Tone::Warning)
        }))
}

fn changes_label(changes: u64) -> String {
    match changes {
        0 => "No changes".into(),
        1 => "1 file changed".into(),
        n => format!("{n} files changed"),
    }
}

/// The rename form as a dialog; the desktop shows it under the row.
struct RenameDialog(Entity<RenameForm>);

impl Focusable for RenameDialog {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.0.focus_handle(cx)
    }
}

impl Render for RenameDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        div().elevation(Elevation::Modal, cx).child(self.0.clone())
    }
}

fn rename_dialog(
    hub: &Entity<crate::hub::Hub>,
    id: &str,
    title: &str,
    window: &mut Window,
    cx: &mut App,
) {
    let form = cx.new(|cx| RenameForm::new(title, cx));
    let (hub, id) = (hub.clone(), id.to_string());
    let handle = window.window_handle();
    cx.subscribe(&form, move |_, event: &RenameEvent, cx| {
        if let RenameEvent::Save(title) = event {
            let patch = ConversationUpdateParamsPatch {
                title: Some(title.clone()),
                ..Default::default()
            };
            hub.update(cx, |hub, cx| hub.update_conversation(id.clone(), patch, cx));
        }
        // The window is in use while its event is handled.
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| ModalLayer::close(window, cx));
        });
    })
    .detach();
    let dialog = cx.new(|_| RenameDialog(form));
    ModalLayer::open(dialog, ModalOptions::default(), window, cx);
}
