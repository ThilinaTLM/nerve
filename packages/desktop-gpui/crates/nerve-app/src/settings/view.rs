//! The Settings tab's view: the nav, the page header with its breadcrumb and
//! actions, and the page body. It remembers its page and inner item in the
//! tab, and lays itself out by the width it measures.

use std::collections::BTreeMap;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, EventEmitter, FocusHandle,
    Focusable, FontWeight, InteractiveElement, IntoElement, ParentElement, Pixels, Point, Render,
    Role, ScrollHandle, StatefulInteractiveElement, Styled, Subscription, Window, canvas, div, px,
    rems,
};
use nerve_ui::components::SettingsSection;
use nerve_ui::prelude::*;

use super::api::daemon_api;
use super::badges::nav_badge_counts;
use super::general_view::GeneralControls;
use super::pages::{self, Page, Subpage};
use super::project_columns::{self, ColumnPage, ProjectColumns};
use super::state::GeneralState;
use super::store::{SettingsStore, settings_store};
use super::ui::ProjectColumnsToggle;
use crate::hub::Hub;
use crate::local_storage::LocalStorage;
use crate::model::assign;

/// Below this tab width the nav becomes a row above the page (the web's
/// container query).
const COMPACT_WIDTH: f32 = 46.;
const NAV_WIDTH: f32 = 14.;
/// The content column is never wider.
const PAGE_WIDTH: f32 = 46.;
/// Below this page width the title of a row goes above its control.
const STACK_ROWS: f32 = 28.;
/// Below this page width the User and Project halves go above each other.
const STACK_HALVES: f32 = 30.;
/// Where list scroll positions are kept, by tab id.
const SCROLL_KEY: &str = "settings.scroll";

pub enum SettingsViewEvent {
    /// Appearance chose a UI size; the workspace owns it.
    SetRemSize(f32),
}

pub struct SettingsView {
    pub(super) hub: Entity<Hub>,
    pub(super) tab_id: String,
    pub(super) page: &'static str,
    item: Option<String>,
    /// The tab's deep-link counter last followed.
    seq: u64,
    pending_section: Option<String>,
    project_name: Option<String>,
    pub(super) state: Entity<GeneralState>,
    store: Entity<SettingsStore>,
    pub(super) general: GeneralControls,
    /// The tab's and the page column's widths, as last painted.
    width: Pixels,
    body: Pixels,
    scroll: ScrollHandle,
    /// The narrow nav row's scroll, and the page it was last scrolled to.
    nav_scroll: ScrollHandle,
    nav_revealed: Option<&'static str>,
    /// The list's scroll position while an inner page is open.
    list_scroll: Point<Pixels>,
    /// A restored scroll position, applied once the page has its content.
    pending_scroll: Option<Pixels>,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SettingsViewEvent> for SettingsView {}

impl Focusable for SettingsView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl SettingsView {
    pub fn new(
        hub: Entity<Hub>,
        tab_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let tab = hub
            .read(cx)
            .tabs(cx)
            .settings(&tab_id)
            .cloned()
            .unwrap_or_default();
        let api = daemon_api(&hub, cx);
        let project_id = tab.project_id.clone();
        let state = cx.new(|cx| GeneralState::new(hub.clone(), api, project_id.clone(), cx));
        let store = settings_store(&hub, cx);
        let general = GeneralControls::new(&state, window, cx);
        let index = hub.read(cx).index.clone();
        let open = hub.read(cx).open.clone();
        let subscriptions = vec![
            cx.observe_in(&state, window, |this, _, window, cx| {
                this.sync_general(window, cx);
                cx.notify();
            }),
            cx.observe(&store, |_, _, cx| cx.notify()),
            cx.observe(&index, |this, _, cx| {
                if this.read_project_name(cx) {
                    cx.notify();
                }
            }),
            cx.observe(&open, |this, _, cx| this.sync_tab(cx)),
            // The nav's badges count what waits for review.
            cx.observe(&hub.read(cx).attention.clone(), |_, _, cx| cx.notify()),
        ];
        let page = pages::get(&tab.page).id;
        let pending_scroll = LocalStorage::get::<BTreeMap<String, (String, f32)>>(cx, SCROLL_KEY)
            .and_then(|saved| saved.get(&tab_id).cloned())
            .filter(|(saved, _)| saved == page && tab.item.is_none())
            .map(|(_, y)| px(y));
        let mut this = Self {
            hub,
            tab_id,
            page,
            item: tab.item,
            seq: tab.seq,
            pending_section: tab.section,
            project_name: None,
            state,
            store,
            general,
            width: Pixels::ZERO,
            body: Pixels::ZERO,
            scroll: ScrollHandle::new(),
            nav_scroll: ScrollHandle::new(),
            nav_revealed: None,
            list_scroll: Point::default(),
            pending_scroll,
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        };
        this.read_project_name(cx);
        this
    }

    fn read_project_name(&mut self, cx: &App) -> bool {
        let name = self
            .state
            .read(cx)
            .project_id()
            .and_then(|id| self.hub.read(cx).project(id, cx))
            .map(|p| p.name.clone());
        assign(&mut self.project_name, name)
    }

    pub(super) fn project_name(&self) -> Option<&str> {
        self.project_name.as_deref()
    }

    /// Whether the project's column is shown on General.
    pub(super) fn columns(&self, cx: &App) -> bool {
        self.project_name.is_some() && ProjectColumns::load(cx).shown(ColumnPage::General)
    }

    pub(super) fn stack_rows(&self, window: &Window) -> bool {
        self.body > Pixels::ZERO && self.body / window.rem_size() < STACK_ROWS
    }

    pub(super) fn stack_halves(&self, window: &Window) -> bool {
        self.body > Pixels::ZERO && self.body / window.rem_size() < STACK_HALVES
    }

    /// Follows a link that opened this tab again.
    fn sync_tab(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.hub.read(cx).tabs(cx).settings(&self.tab_id).cloned() else {
            return;
        };
        if tab.seq == self.seq {
            return;
        }
        self.seq = tab.seq;
        self.page = pages::get(&tab.page).id;
        self.item = tab.item;
        self.pending_section = tab.section;
        self.pending_scroll = None;
        self.general.close_picker();
        if self.pending_section.is_none() {
            self.scroll.set_offset(Point::default());
        }
        cx.notify();
    }

    fn remember(&mut self, cx: &mut Context<Self>) {
        let (id, page, item) = (self.tab_id.clone(), self.page, self.item.clone());
        self.hub
            .update(cx, |hub, cx| hub.set_settings_location(&id, page, item, cx));
        cx.notify();
    }

    /// Shows a page's list; choosing the open page again closes its item.
    pub(super) fn show_page(&mut self, page: &'static str, cx: &mut Context<Self>) {
        if page == self.page {
            self.back(cx);
            return;
        }
        self.page = page;
        self.item = None;
        self.list_scroll = Point::default();
        self.pending_scroll = None;
        self.general.close_picker();
        self.scroll.set_offset(Point::default());
        self.remember(cx);
    }

    fn open_item(&mut self, item: &str, cx: &mut Context<Self>) {
        self.list_scroll = self.scroll.offset();
        self.item = Some(item.to_string());
        self.scroll.set_offset(Point::default());
        self.remember(cx);
    }

    /// Returns from an inner page to its list, scrolled as it was left;
    /// `false` when no inner page is open.
    pub fn back(&mut self, cx: &mut Context<Self>) -> bool {
        if self.item.take().is_none() {
            return false;
        }
        self.scroll.set_offset(self.list_scroll);
        self.remember(cx);
        true
    }

    fn save_scroll(&self, cx: &mut Context<Self>) {
        if self.item.is_some() || self.pending_scroll.is_some() {
            return;
        }
        let mut saved = LocalStorage::get::<BTreeMap<String, (String, f32)>>(cx, SCROLL_KEY)
            .unwrap_or_default();
        saved.insert(
            self.tab_id.clone(),
            (self.page.to_string(), f32::from(self.scroll.offset().y)),
        );
        LocalStorage::set(cx, SCROLL_KEY, &saved);
    }

    // ---------- nav ----------

    fn nav_item(
        &self,
        page: &'static Page,
        count: usize,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = page.id == self.page;
        let name = match count {
            0 => page.label.to_string(),
            n => format!("{}, {n} need you", page.label),
        };
        let warning = cx.theme().status(Tone::Warning);
        let badge_text = cx.theme().colors.surface.editor;
        ButtonLike::new(page.id, name)
            .size(ControlSize::Large)
            .selected(active)
            .when(!compact, ButtonLike::full_width)
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.show_page(page.id, cx)))
            .child(
                Icon::new(page.icon)
                    .size(IconSize::Medium)
                    .color(if active {
                        TextColor::Accent
                    } else {
                        TextColor::Muted
                    }),
            )
            .child(
                div()
                    .pl_1()
                    .whitespace_nowrap()
                    .when(!compact, |el| el.flex_1())
                    .when(active, |el| el.font_weight(FontWeight::MEDIUM))
                    .child(page.label),
            )
            .when(count > 0, |el| {
                el.child(
                    h_flex()
                        .h_4()
                        .min_w_4()
                        .px_1()
                        .justify_center()
                        .rounded_full()
                        .bg(warning.fg)
                        .text_color(badge_text)
                        .text_role(TextRole::Caption)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(count.to_string()),
                )
            })
            .into_any_element()
    }

    /// A failed save, or a restart it needs.
    fn save_notice(&self, cx: &App) -> Option<AnyElement> {
        let (tone, text) = self.store.read(cx).notice()?;
        Some(
            h_flex()
                .id("settings-save-state")
                .role(Role::Status)
                .aria_label(text.clone())
                .items_start()
                .gap_2()
                .child(div().mt_1p5().flex_none().child(StatusDot::new(tone)))
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .text_role(TextRole::Caption)
                        .text_color(cx.theme().colors.text.muted)
                        .child(text),
                )
                .into_any_element(),
        )
    }

    fn nav(&self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let project = self.state.read(cx).project_id().map(str::to_string);
        let counts = nav_badge_counts(&self.hub, project.as_deref(), cx);
        // The narrow row holds the items themselves, so it can scroll to one.
        let groups: Vec<AnyElement> = pages::NAV
            .iter()
            .flat_map(|(title, ids)| {
                let items: Vec<_> = ids
                    .iter()
                    .map(|id| {
                        let count = counts.get(*id).copied().unwrap_or(0);
                        self.nav_item(pages::get(id), count, compact, cx)
                    })
                    .collect();
                if compact {
                    items
                } else {
                    vec![
                        v_flex()
                            .gap_0p5()
                            // Over the row icons, which sit at the rows' `px_2`.
                            .child(div().px_2().pb_1().child(GroupLabel::new(*title).flush()))
                            .children(items)
                            .into_any_element(),
                    ]
                }
            })
            .collect();
        let list = div()
            .id("settings-nav")
            .role(Role::Navigation)
            .aria_label("Settings pages")
            .flex()
            .min_h_0();
        let list = if compact {
            list.flex_row()
                .gap_1()
                .overflow_x_scroll()
                .track_scroll(&self.nav_scroll)
                .children(groups)
        } else {
            list.flex_col()
                .flex_1()
                .gap_5()
                .pr_3()
                .overflow_y_scroll()
                .children(groups)
        };
        v_flex()
            .flex_none()
            .gap_3()
            .bg(c.surface.chrome)
            .border_color(c.border.variant)
            .when(compact, |el| el.w_full().border_b_1().p_2().gap_2())
            .when(!compact, |el| {
                el.w(rems(NAV_WIDTH)).h_full().border_r_1().py_3().pl_2()
            })
            .child(list)
            .children(self.save_notice(cx).map(|notice| {
                div()
                    .flex_none()
                    .when(!compact, |el| {
                        el.mr_3()
                            .px_1p5()
                            .pt_3()
                            .border_t_1()
                            .border_color(c.border.variant)
                    })
                    .when(compact, |el| el.px_1p5())
                    .child(notice)
            }))
            .into_any_element()
    }

    // ---------- page ----------

    fn header(
        &self,
        page: &'static Page,
        sub: Option<&'static Subpage>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let muted = cx.theme().colors.text.muted;
        let mut title = h_flex()
            .min_w_0()
            .gap_1()
            .text_role(TextRole::Heading)
            .font_weight(FontWeight::MEDIUM);
        title = match sub {
            Some(sub) => title
                .child(
                    Button::new("settings-breadcrumb", page.label)
                        .size(ControlSize::Small)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.back(cx);
                        })),
                )
                .child(Icon::new(IconName::ChevronRight).size(IconSize::Small))
                .child(div().truncate().child(sub.label)),
            None => title.child(page.label),
        };
        let toggle = (page.id == "general" && self.item.is_none() && self.project_name.is_some())
            .then(|| {
                let weak = cx.weak_entity();
                ProjectColumnsToggle::new(
                    self.columns(cx),
                    self.state.read(cx).project_override_count(),
                    move |shown, _, cx| {
                        project_columns::set_shown(ColumnPage::General, shown, cx);
                        let _ = weak.update(cx, |_, cx| cx.notify());
                    },
                )
            });
        v_flex()
            .pb_1()
            .gap_0p5()
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .justify_between()
                    .gap_3()
                    .min_h(ControlSize::Large.height())
                    .child(
                        div()
                            .id("settings-title")
                            .role(Role::Heading)
                            .aria_label(match sub {
                                Some(sub) => format!("{} › {}", page.label, sub.label),
                                None => page.label.to_string(),
                            })
                            .min_w_0()
                            .child(title),
                    )
                    .children(toggle),
            )
            .child(
                div()
                    .text_color(muted)
                    .child(sub.map_or(page.description, |s| s.description)),
            )
            .into_any_element()
    }

    fn more_section(&self, page: &'static Page, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let rows = page.subpages.iter().map(|sub| {
            ButtonLike::new(sub.id, sub.label)
                .auto_height()
                .full_width()
                .on_click(
                    cx.listener(move |this, _: &ClickEvent, _, cx| this.open_item(sub.id, cx)),
                )
                .child(
                    h_flex()
                        .w_full()
                        .gap_3()
                        .py_1()
                        .child(
                            h_flex()
                                .flex_none()
                                .size(rems(2.))
                                .justify_center()
                                .rounded(nerve_ui::style::radius::MD)
                                .bg(c.element.hover)
                                .child(Icon::new(sub.icon)),
                        )
                        .child(
                            v_flex().flex_1().min_w_0().child(sub.label).child(
                                div()
                                    .text_role(TextRole::Caption)
                                    .text_color(c.text.muted)
                                    .child(sub.description),
                            ),
                        )
                        .child(Icon::new(IconName::ChevronRight).size(IconSize::Small)),
                )
        });
        SettingsSection::new("settings-more", "More")
            .divided()
            .rows(rows.map(IntoElement::into_any_element))
            .into_any_element()
    }

    /// The page's blocks under its header, each named by its section id.
    fn blocks(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        let page = pages::get(self.page);
        let sub = self
            .item
            .as_deref()
            .and_then(|item| page.subpages.iter().find(|s| s.id == item));
        let mut blocks = vec![("", self.header(page, sub, cx))];
        let unported = || {
            EmptyState::new("Not yet available in the native app", "")
                .card()
                .into_any_element()
        };
        match (page.id, sub) {
            (_, Some(_)) => blocks.push(("", unported())),
            ("general", None) => {
                blocks.extend(self.general_blocks(window, cx));
                blocks.push(("more", self.more_section(page, cx)));
            }
            ("workbench", None) => blocks.push(("appearance", self.appearance(window, cx))),
            _ => {
                blocks.push(("", unported()));
                if !page.subpages.is_empty() {
                    blocks.push(("more", self.more_section(page, cx)));
                }
            }
        }
        blocks
    }
}

/// Records an element's width; a change is applied after the frame.
fn width_probe(
    view: Entity<SettingsView>,
    field: fn(&mut SettingsView) -> &mut Pixels,
) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let width = bounds.size.width;
            let view = view.clone();
            window.defer(cx, move |_, cx| {
                view.update(cx, |this, cx| {
                    if assign(field(this), width) {
                        cx.notify();
                    }
                })
            });
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        let compact = self.width > Pixels::ZERO && self.width / window.rem_size() < COMPACT_WIDTH;
        self.save_scroll(cx);
        // Once per page and layout, so the user's own scrolling stays.
        if !compact {
            self.nav_revealed = None;
        } else if assign(&mut self.nav_revealed, Some(self.page)) {
            let mut ids = pages::NAV.iter().flat_map(|(_, ids)| ids.iter());
            if let Some(ix) = ids.position(|id| *id == self.page) {
                self.nav_scroll.scroll_to_item(ix);
            }
        }
        let blocks = self.blocks(window, cx);
        // Jump to a linked section or restore the scroll once it exists.
        if let Some(section) = &self.pending_section
            && let Some(ix) = blocks.iter().position(|(id, _)| id == section)
        {
            self.scroll.scroll_to_top_of_item(ix);
            self.pending_section = None;
        }
        if let Some(y) = self.pending_scroll
            && self.general_ready(cx)
        {
            self.scroll.set_offset(Point::new(Pixels::ZERO, y));
            self.pending_scroll = None;
        }
        let view = cx.entity();
        let body = blocks.into_iter().enumerate().map(|(ix, (_, block))| {
            div()
                .w_full()
                .flex()
                .flex_none()
                .justify_center()
                .px(if compact { rems(1.) } else { rems(1.5) })
                .child(
                    div()
                        .relative()
                        .w_full()
                        .min_w_0()
                        .max_w(rems(PAGE_WIDTH))
                        .when(ix == 0, |el| {
                            el.child(width_probe(view.clone(), |v| &mut v.body))
                        })
                        .child(block),
                )
        });
        let scroll = div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(
                div()
                    .id("settings-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .flex()
                    .flex_col()
                    .gap_5()
                    .pt_6()
                    .pb_16()
                    .children(body),
            )
            .vertical_scrollbar("settings-scrollbar", &self.scroll);
        div()
            .id("settings")
            .key_context("Settings")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .flex()
            .when(compact, |el| el.flex_col())
            .bg(c.surface.editor)
            .text_role(TextRole::Ui)
            .text_color(c.text.default)
            .child(width_probe(view.clone(), |v| &mut v.width))
            .child(self.nav(compact, cx))
            .child(scroll)
    }
}
