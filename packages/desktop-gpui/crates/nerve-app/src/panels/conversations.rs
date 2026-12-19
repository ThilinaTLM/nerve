//! The selected project's conversations, as in the web app's Conversations
//! panel: pinned and needs-you first, then by the day of the last prompt;
//! two-line titles with an activity glyph, age, and a second line for what
//! needs the user and linked pull requests or issues. Search ranks titles,
//! status words and references.

use std::cell::Cell;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::time::Duration;

use chrono::Local;
use gpui::{
    Animation, AnimationExt, AnyElement, App, AppContext, Bounds, ClickEvent, Context, Entity,
    FocusHandle, FontWeight, HighlightStyle, InteractiveElement, IntoElement, ListAlignment,
    ListOffset, ListState, MouseButton, MouseDownEvent, ParentElement, Pixels, Point, Render, Role,
    SharedString, StatefulInteractiveElement, Styled, StyledText, Subscription, Window, anchored,
    deferred, div, list, prelude::FluentBuilder, pulsating_between, px, rems,
};
use nerve_client::contracts::{
    ConversationSummary, ConversationSummaryReferencesItem as Reference,
    ConversationSummaryReferencesItemRelationship as Relationship, ConversationUpdateParamsPatch,
};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;
use nerve_ui::text_area::{NavKey, TextArea, TextAreaEvent};

use crate::actions::{Dismiss, NewConversation};
use crate::activity::{Indicator, pending_input_title};
use crate::conversation_list::{self as model, Row, SectionKey};
use crate::local_storage::LocalStorage;
use crate::panels::conversation_dialogs::{CleanUpDialog, RenameEvent, RenameForm};
use crate::shell::dock::DockSide;
use crate::shell::panel::{Panel, panel_header};
use crate::store::Store;

/// The "Hide completed" preference's key in [`LocalStorage`].
const HIDE_COMPLETED_KEY: &str = "conversations.hideCompleted";

/// One item of the virtualised list.
#[derive(Clone)]
enum Entry {
    Header { key: SectionKey, count: usize },
    Row { row: Row, faded: bool },
}

impl Entry {
    fn key(&self) -> String {
        match self {
            Entry::Header { key, .. } => format!("h:{key:?}"),
            Entry::Row { row, .. } => row.conversation.id.clone(),
        }
    }
}

struct Rename {
    id: String,
    form: Entity<RenameForm>,
    anchor: Rc<Cell<Option<Bounds<Pixels>>>>,
    _subscription: Subscription,
}

/// A project's search text and scroll position in the list.
struct ProjectView {
    query: String,
    scroll: ListOffset,
}

pub struct ConversationsPanel {
    store: Entity<Store>,
    search: Entity<TextArea>,
    list: ListState,
    entries: Rc<Vec<Entry>>,
    /// Conversations listed (not counting headers).
    count: usize,
    /// What the entries were built from, to skip rebuilding on unrelated
    /// store changes (e.g. streaming).
    fingerprint: u64,
    query: String,
    hide_completed: bool,
    /// The project the list shows. Search text and scroll position belong
    /// to it: `views` keeps them for the others, and the menu, rename form
    /// and settings popover close when it changes.
    project: Option<String>,
    views: HashMap<String, ProjectView>,
    /// The scroll position to apply at the next rebuild.
    restore_scroll: Option<ListOffset>,
    settings_open: bool,
    /// The row whose context menu is open, and where.
    menu: Option<(Rc<ConversationSummary>, Point<Pixels>)>,
    /// Focused while the menu is open, so Escape reaches it.
    menu_focus: FocusHandle,
    /// The conversation being renamed, its form, and its row's bounds (the
    /// popover hangs below the row).
    rename: Option<Rename>,
    /// Short repository names for reference tags.
    repo_labels: Rc<HashMap<String, String>>,
    /// Each project folder's GitHub `origin` (`host/owner/repo`), read once.
    remotes: HashMap<String, Option<String>>,
    _subscriptions: Vec<Subscription>,
}

impl ConversationsPanel {
    pub fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| {
            let mut area = TextArea::new(cx)
                .placeholder("Search conversations")
                .single_line(true);
            area.set_intercept_navigation(true);
            area
        });
        let subscriptions = vec![
            cx.observe(&store, |this, _, cx| this.rebuild(cx)),
            cx.subscribe(&search, |this, search, e: &TextAreaEvent, cx| match e {
                TextAreaEvent::Changed => this.rebuild(cx),
                TextAreaEvent::Navigate(NavKey::Escape) => {
                    search.update(cx, |s, cx| s.clear(cx));
                }
                _ => {}
            }),
        ];
        let mut panel = Self {
            store,
            search,
            list: ListState::new(0, ListAlignment::Top, px(400.)),
            entries: Rc::new(Vec::new()),
            count: 0,
            fingerprint: 0,
            query: String::new(),
            hide_completed: LocalStorage::get(cx, HIDE_COMPLETED_KEY).unwrap_or(false),
            project: None,
            views: HashMap::new(),
            restore_scroll: None,
            settings_open: false,
            menu: None,
            menu_focus: cx.focus_handle(),
            rename: None,
            repo_labels: Rc::new(HashMap::new()),
            remotes: HashMap::new(),
            _subscriptions: subscriptions,
        };
        panel.rebuild(cx);
        panel
    }

    fn conversations<'a>(&self, cx: &'a App) -> &'a [ConversationSummary] {
        let store = self.store.read(cx);
        store
            .selected_project
            .as_deref()
            .and_then(|id| store.conversations.get(id))
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// The selected project's GitHub repository, from its `origin` remote.
    fn current_repository(&mut self, cx: &App) -> Option<String> {
        let store = self.store.read(cx);
        let id = store.selected_project.as_deref()?;
        let directory = store.project(id)?.directory.clone();
        self.remotes
            .entry(directory)
            .or_insert_with_key(|d| model::github_repository(d))
            .clone()
    }

    /// Rebuilds the entries when the conversations, the query or the
    /// preference changed, keeping the scroll position unless the query did.
    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let selected = self.store.read(cx).selected_project.clone();
        if selected != self.project {
            self.switch_project(selected, cx);
        }
        let query = self.search.read(cx).text().trim().to_string();
        let conversations = self.conversations(cx);
        let mut hasher = DefaultHasher::new();
        self.store.read(cx).selected_project.hash(&mut hasher);
        (&query, self.hide_completed).hash(&mut hasher);
        let unseen = self.store.read(cx).unseen.clone();
        let mut unseen_ids: Vec<_> = unseen.iter().collect();
        unseen_ids.sort();
        unseen_ids.hash(&mut hasher);
        for c in conversations {
            (
                &c.id,
                &c.updated_at,
                &c.title,
                &c.pinned_at,
                &c.completed_at,
            )
                .hash(&mut hasher);
            (
                c.pending_input.is_some(),
                c.pending_work,
                c.references.len(),
            )
                .hash(&mut hasher);
            format!("{:?}", c.status).hash(&mut hasher);
        }
        let fingerprint = hasher.finish();
        if fingerprint == self.fingerprint && !self.entries.is_empty() {
            cx.notify();
            return;
        }
        self.fingerprint = fingerprint;
        self.repo_labels = Rc::new(model::repository_labels(
            conversations.iter().flat_map(|c| &c.references),
        ));

        let mut entries = Vec::new();
        let mut count = 0;
        let mut push = |key: SectionKey, rows: Vec<Row>| {
            count += rows.len();
            entries.push(Entry::Header {
                key,
                count: rows.len(),
            });
            entries.extend(rows.into_iter().map(|row| Entry::Row {
                row,
                faded: key.faded(),
            }));
        };
        if query.is_empty() {
            let today = Local::now().date_naive();
            for section in model::sections(conversations, today, self.hide_completed) {
                push(section.key, section.rows);
            }
        } else {
            let hits = model::search(conversations, &query, &unseen);
            if !hits.is_empty() {
                push(SectionKey::Results, hits);
            }
        }

        let restore = self.restore_scroll.take();
        let same_items = restore.is_none()
            && entries.len() == self.entries.len()
            && entries
                .iter()
                .zip(self.entries.iter())
                .all(|(a, b)| a.key() == b.key());
        if let Some(offset) = restore {
            self.list.reset(entries.len());
            self.list.scroll_to(ListOffset {
                item_ix: offset.item_ix.min(entries.len()),
                offset_in_item: offset.offset_in_item,
            });
        } else if same_items {
            self.list.remeasure();
        } else if query != self.query {
            self.list.reset(entries.len());
        } else {
            let top = self.list.logical_scroll_top();
            self.list.reset(entries.len());
            self.list.scroll_to(ListOffset {
                item_ix: top.item_ix.min(entries.len()),
                offset_in_item: top.offset_in_item,
            });
        }
        self.query = query;
        self.entries = Rc::new(entries);
        self.count = count;
        cx.notify();
    }

    /// Parks the old project's search and scroll position and brings back
    /// the new one's (an empty search at the top the first time).
    fn switch_project(&mut self, project: Option<String>, cx: &mut Context<Self>) {
        if let Some(old) = self.project.take() {
            self.views.insert(
                old,
                ProjectView {
                    query: self.search.read(cx).text().to_string(),
                    scroll: self.list.logical_scroll_top(),
                },
            );
        }
        self.menu = None;
        self.rename = None;
        self.settings_open = false;
        let view = project.as_ref().and_then(|p| self.views.get(p));
        let query = view.map(|v| v.query.clone()).unwrap_or_default();
        self.restore_scroll = Some(view.map(|v| v.scroll).unwrap_or(ListOffset {
            item_ix: 0,
            offset_in_item: px(0.),
        }));
        self.project = project;
        self.fingerprint = 0;
        if self.search.read(cx).text() != query {
            self.search.update(cx, |s, cx| s.set_text(query, cx));
        }
    }

    fn set_hide_completed(&mut self, hide: bool, cx: &mut Context<Self>) {
        self.hide_completed = hide;
        LocalStorage::set(cx, HIDE_COMPLETED_KEY, &hide);
        self.rebuild(cx);
    }

    fn settings_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let open = self.settings_open;
        let hide = self.hide_completed;
        let this = cx.entity().downgrade();
        let dismiss = this.clone();
        let clean_up = this.clone();
        let can_clean_up = !self.conversations(cx).is_empty();
        Popover::new(
            "conversation-settings-popover",
            IconButton::new(
                "conversation-settings",
                IconName::Settings,
                "Conversation settings",
            )
            .size(ControlSize::Medium)
            .selected(open)
            .on_click(cx.listener(|this, _, _, cx| {
                this.settings_open = !this.settings_open;
                cx.notify();
            })),
        )
        .placement(PopoverPlacement::BelowEnd)
        .when(open, |p| {
            p.content(
                v_flex()
                    .w(rems(16.))
                    .p_2()
                    .gap_1()
                    .child(GroupLabel::new("Conversation list").dense())
                    .child(
                        Switch::new("hide-completed", "Hide completed", hide)
                            .description("Done conversations stay searchable.")
                            .full_width()
                            .on_toggle(move |on, _, cx| {
                                let _ = this.update(cx, |p, cx| p.set_hide_completed(on, cx));
                            }),
                    )
                    .child(Divider::horizontal())
                    .child(
                        Button::new("clean-up", "Clean up conversations")
                            .icon(IconName::Trash2)
                            .disabled(!can_clean_up)
                            .on_click(move |_, window, cx| {
                                let _ = clean_up.update(cx, |p, cx| {
                                    p.settings_open = false;
                                    let project = p.store.read(cx).selected_project.clone();
                                    if let Some(project) = project {
                                        CleanUpDialog::open(p.store.clone(), project, window, cx);
                                    }
                                    cx.notify();
                                });
                            }),
                    ),
            )
        })
        .on_dismiss(move |_, cx| {
            let _ = dismiss.update(cx, |p, cx| {
                p.settings_open = false;
                cx.notify();
            });
        })
        .into_any_element()
    }

    fn search_field(&self, cx: &App) -> impl IntoElement {
        let c = &cx.theme().colors;
        h_flex()
            .mx_2()
            .mb_1p5()
            .h(ControlSize::Large.height())
            // The web's icon at 8px inside the field and the text at 28px.
            .pl(rems(0.4375))
            .pr_2()
            .gap(rems(0.4375))
            .rounded(radius::MD)
            .border_1()
            .border_color(c.border.input)
            .text_role(TextRole::Ui)
            .text_color(c.text.default)
            .child(
                Icon::new(IconName::Search)
                    .size(IconSize::Medium)
                    .color(TextColor::Muted),
            )
            .child(div().flex_1().min_w_0().child(self.search.clone()))
    }

    fn empty_state(&self, cx: &App) -> AnyElement {
        let store = self.store.read(cx);
        let Some(_) = store.selected_project.as_deref() else {
            return empty(
                None,
                "No project selected.",
                "Use the projects button in the title bar to get started.",
                false,
            );
        };
        let has_any = !self.conversations(cx).is_empty();
        let (title, detail) = if !self.query.is_empty() {
            ("No matches", "Try a status, PR number, or part of a title.")
        } else if has_any {
            ("Everything is done", "Search “done” to find them.")
        } else {
            (
                "No conversations yet",
                "Conversations are scoped to this project.",
            )
        };
        empty(Some(IconName::MessagesSquare), title, detail, true)
    }

    fn start_rename(
        &mut self,
        conv: &ConversationSummary,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let form = cx.new(|cx| RenameForm::new(&conv.title, window, cx));
        let id = conv.id.clone();
        let subscription = cx.subscribe(&form, move |this, _, e: &RenameEvent, cx| {
            if let RenameEvent::Save(title) = e {
                let patch = ConversationUpdateParamsPatch {
                    title: Some(title.clone()),
                    ..Default::default()
                };
                let id = id.clone();
                this.store
                    .update(cx, |s, cx| s.update_conversation(id, patch, cx));
            }
            this.rename = None;
            cx.notify();
        });
        self.rename = Some(Rename {
            id: conv.id.clone(),
            form,
            anchor: Rc::new(Cell::new(None)),
            _subscription: subscription,
        });
        self.menu = None;
        cx.notify();
    }

    /// The rename popover, below its row (once the row has been laid out).
    fn rename_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let rename = self.rename.as_ref()?;
        let bounds = rename.anchor.get()?;
        Some(
            deferred(
                anchored()
                    .position(bounds.bottom_left() + gpui::point(px(4.), px(2.)))
                    .snap_to_window_with_margin(gpui::Edges::all(px(8.)))
                    .child(
                        div()
                            .occlude()
                            .elevation(Elevation::Elevated, cx)
                            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                                this.rename = None;
                                cx.notify();
                            }))
                            .child(rename.form.clone()),
                    ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }

    fn menu_overlay(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (conv, position) = self.menu.clone()?;
        let store = self.store.clone();
        let id = conv.id.clone();
        let update = |patch: ConversationUpdateParamsPatch| {
            let store = store.clone();
            let id = id.clone();
            move |_: &mut Window, cx: &mut App| {
                store.update(cx, |s, cx| {
                    s.update_conversation(id.clone(), patch.clone(), cx)
                });
            }
        };
        let open = {
            let store = store.clone();
            let id = id.clone();
            move |_: &mut Window, cx: &mut App| {
                store.update(cx, |s, cx| s.open_conversation(id.clone(), cx));
            }
        };
        let pinned = conv.pinned_at.is_some();
        let done = conv.completed_at.is_some();
        let panel = cx.entity().downgrade();
        let rename = {
            let conv = conv.clone();
            move |window: &mut Window, cx: &mut App| {
                let _ = panel.update(cx, |p, cx| p.start_rename(&conv, window, cx));
            }
        };
        let delete = {
            let store = store.clone();
            let id = id.clone();
            let title = model::plain_title(&conv.title);
            move |window: &mut Window, cx: &mut App| {
                let store = store.clone();
                let id = id.clone();
                ConfirmDialog::open(
                    Confirm {
                        title: "Delete conversation?".into(),
                        description: Some(format!("This permanently removes “{title}”.").into()),
                        confirm_label: "Delete".into(),
                        destructive: true,
                    },
                    move |_, cx| store.update(cx, |s, cx| s.delete_conversation(id.clone(), cx)),
                    window,
                    cx,
                );
            }
        };
        let mut entries = vec![
            MenuEntry::item("Open", open).icon(IconName::MessageSquareText),
            MenuEntry::item("New chat", |window, cx| {
                window.dispatch_action(Box::new(NewConversation), cx)
            })
            .icon(IconName::MessageSquarePlus),
            MenuEntry::Separator,
            MenuEntry::item("Rename", rename).icon(IconName::NotebookPen),
            MenuEntry::item(
                if pinned { "Unpin" } else { "Pin" },
                update(ConversationUpdateParamsPatch {
                    pinned: Some(!pinned),
                    ..Default::default()
                }),
            )
            .icon(if pinned {
                IconName::PinOff
            } else {
                IconName::Pin
            }),
            MenuEntry::item(
                if done { "Reopen" } else { "Mark done" },
                update(ConversationUpdateParamsPatch {
                    completed: Some(!done),
                    ..Default::default()
                }),
            )
            .icon(if done {
                IconName::RotateCcw
            } else {
                IconName::CircleCheck
            }),
        ];
        if matches!(Indicator::of(&conv), Indicator::Error | Indicator::Aborted) {
            entries.push(
                MenuEntry::item(
                    "Clear status",
                    update(ConversationUpdateParamsPatch {
                        clear_status: Some(true),
                        ..Default::default()
                    }),
                )
                .icon(IconName::CircleOff),
            );
        }
        let links: Vec<_> = conv
            .references
            .iter()
            .filter_map(|r| Some((model::reference_description(r), model::reference_url(r)?)))
            .collect();
        if !links.is_empty() {
            entries.push(MenuEntry::Header("Open on GitHub".into()));
            for (label, url) in links {
                let url = url.to_string();
                entries.push(
                    MenuEntry::item(label, move |_, cx| cx.open_url(&url))
                        .icon(IconName::ExternalLink),
                );
            }
        }
        entries.push(MenuEntry::Separator);
        entries.push(
            MenuEntry::item("Copy ID", move |_, cx| {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(id.clone()))
            })
            .icon(IconName::Copy),
        );
        entries.push(
            MenuEntry::item("Delete", delete)
                .icon(IconName::Trash2)
                .destructive(),
        );
        let this = cx.entity().downgrade();
        Some(
            deferred(
                anchored().position(position).snap_to_window().child(
                    div()
                        .track_focus(&self.menu_focus)
                        .on_action(cx.listener(|this, _: &Dismiss, _, cx| {
                            this.menu = None;
                            cx.notify();
                        }))
                        .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                            this.menu = None;
                            cx.notify();
                        }))
                        .child(ContextMenu::new("conversation-menu", entries).on_dismiss(
                            move |_, cx| {
                                let _ = this.update(cx, |p, cx| {
                                    p.menu = None;
                                    cx.notify();
                                });
                            },
                        )),
                ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }
}

impl Panel for ConversationsPanel {
    const ID: &'static str = "conversations";
    const ICON: IconName = IconName::MessagesSquare;
    const DEFAULT_SIDE: DockSide = DockSide::Left;

    fn title(&self, _cx: &App) -> SharedString {
        "Conversations".into()
    }

    fn count(&self, _cx: &App) -> Option<SharedString> {
        Some(self.count.to_string().into())
    }

    fn badge(&self, cx: &App) -> bool {
        self.conversations(cx)
            .iter()
            .any(|c| c.pending_input.is_some())
    }
}

impl Render for ConversationsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = self.store.read(cx);
        let active = store.active_conversation().map(str::to_string);
        let open: Rc<Vec<String>> = Rc::new(
            store
                .threads
                .iter()
                .map(|t| t.read(cx).id.clone())
                .collect(),
        );
        let has_project = store.selected_project.is_some();
        let unseen = Rc::new(store.unseen.clone());
        let current_repo: Rc<Option<String>> = Rc::new(self.current_repository(cx));
        let labels = self.repo_labels.clone();
        let renaming = self
            .rename
            .as_ref()
            .map(|r| (r.id.clone(), r.anchor.clone()));
        let entries = self.entries.clone();
        let menu_open = self.menu.is_some();
        let this = cx.entity().downgrade();

        let body = if entries.is_empty() {
            self.empty_state(cx)
        } else {
            div()
                .id("conversation-list")
                .role(Role::List)
                .aria_label("Conversations")
                .flex_1()
                .min_h_0()
                .relative()
                .px_2()
                .child(
                    list(self.list.clone(), move |ix, _window, cx| {
                        match &entries[ix] {
                            Entry::Header { key, count } => section_header(*key, *count),
                            Entry::Row { row, faded } => {
                                let id = &row.conversation.id;
                                RowView {
                                    row: row.clone(),
                                    faded: *faded,
                                    active: active.as_deref() == Some(id.as_str()),
                                    open: open.contains(id),
                                    unseen: unseen.contains(id),
                                    current_repo: current_repo.clone(),
                                    labels: labels.clone(),
                                    anchor: renaming
                                        .as_ref()
                                        .filter(|(rid, _)| rid == id)
                                        .map(|(_, a)| a.clone()),
                                    menu_open,
                                    panel: this.clone(),
                                }
                                .render(cx)
                            }
                        }
                    })
                    .size_full()
                    .pb_2(),
                )
                .child(Scrollbar::new("conversation-scrollbar", self.list.clone()))
                .into_any_element()
        };

        v_flex()
            .size_full()
            .child(panel_header(
                "Conversations",
                self.count(cx),
                [
                    self.settings_button(cx),
                    IconButton::new("new-conversation", IconName::Plus, "New chat")
                        .size(ControlSize::Medium)
                        .disabled(!has_project)
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(NewConversation), cx)
                        })
                        .into_any_element(),
                ],
            ))
            .child(self.search_field(cx))
            .child(body)
            .children(self.menu_overlay(cx))
            .children(self.rename_overlay(cx))
    }
}

/// A date group's label, as the web places it (`px-1 pt-3 pb-1`): its text
/// 4px inside the search field's edge, in line with the rows' background.
fn section_header(key: SectionKey, count: usize) -> AnyElement {
    div()
        .px_1()
        .pt_3()
        .pb_1()
        .child(
            GroupLabel::new(key.label())
                .flush()
                .count(count)
                .when(key == SectionKey::Pinned, |g| g.icon(IconName::Pin)),
        )
        .into_any_element()
}

fn empty(icon: Option<IconName>, title: &str, detail: &str, action: bool) -> AnyElement {
    v_flex()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_1()
        .px_6()
        .pb_12()
        .children(icon.map(|i| {
            div().mb_1().child(
                Icon::new(i)
                    .size(IconSize::Large)
                    .color(TextColor::Placeholder),
            )
        }))
        .child(Label::new(title.to_string()).weight(FontWeight::MEDIUM))
        .child(
            div().text_center().child(
                Label::new(detail.to_string())
                    .role(TextRole::Caption)
                    .color(TextColor::Muted),
            ),
        )
        .when(action, |el| {
            el.child(
                div().mt_2().child(
                    Button::new("empty-new-chat", "New chat")
                        .icon(IconName::Plus)
                        .style(ButtonStyle::Outlined)
                        .size(ControlSize::Small)
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(NewConversation), cx)
                        }),
                ),
            )
        })
        .into_any_element()
}

/// One conversation row.
struct RowView {
    row: Row,
    faded: bool,
    active: bool,
    open: bool,
    /// Has a result the user has not opened.
    unseen: bool,
    current_repo: Rc<Option<String>>,
    labels: Rc<HashMap<String, String>>,
    /// Set on the row being renamed: records its bounds for the popover.
    anchor: Option<Rc<Cell<Option<Bounds<Pixels>>>>>,
    /// A context menu is open: no tooltips over it.
    menu_open: bool,
    panel: gpui::WeakEntity<ConversationsPanel>,
}

impl RowView {
    fn render(self, cx: &mut App) -> AnyElement {
        let c = cx.theme().colors.clone();
        let conv = self.row.conversation.clone();
        let indicator = Indicator::of(&conv).with_unseen(self.unseen);
        let title = model::plain_title(&conv.title);
        let prompt_at = model::last_prompt_at(&conv).to_string();
        let status = status_label(&conv, indicator);
        let (refs, overflow) =
            model::reference_slots(&conv.references, self.row.matched_reference.as_deref());

        let mut tooltip = vec![title.clone()];
        tooltip.extend(conv.references.iter().map(model::reference_description));
        tooltip.push(match &conv.pending_input {
            Some(p) => pending_input_title(&conv.id, p),
            None => indicator.label().to_string(),
        });
        tooltip.push(format!("{} sub-agents", conv.child_count));
        tooltip.push(model::exact_time(&prompt_at));
        tooltip.push(conv.id.clone());

        let title_color = if self.faded && !self.active {
            c.text.muted
        } else {
            c.text.default
        };
        let highlights = highlight_ranges(&title, &self.row.highlight)
            .into_iter()
            .map(|r| {
                (
                    r,
                    HighlightStyle {
                        background_color: Some(c.text.accent.opacity(0.3)),
                        color: Some(c.text.default),
                        ..Default::default()
                    },
                )
            });
        let title_el = div()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .text_color(title_color)
            .text_ellipsis()
            // The web's `leading-4`: list titles wrap tighter than prose.
            .line_height(rems(1.))
            .line_clamp(2)
            .child(StyledText::new(title.clone()).with_highlights(highlights));

        let meta = (status.is_some() || !refs.is_empty()).then(|| {
            h_flex()
                .min_w_0()
                .gap_2p5()
                .text_role(TextRole::Caption)
                .text_color(c.text.muted)
                .children(status.map(|(text, color)| {
                    div()
                        .flex_none()
                        .child(Label::new(text).role(TextRole::Caption).color(color))
                }))
                .children(refs.iter().map(|r| {
                    reference_tag(
                        model::reference_label(r, &self.labels, self.current_repo.as_deref()),
                        r,
                        self.row.matched_reference.as_deref() == Some(r.resource_key.as_str()),
                        &c,
                    )
                }))
                .when(overflow > 0, |el| {
                    el.child(div().flex_none().child(format!("+{overflow}")))
                })
        });

        let id = conv.id.clone();
        let store_panel = self.panel.clone();
        let menu_panel = self.panel.clone();
        let menu_conv = conv.clone();
        let hover = c.ghost.hover;
        // The web's `my-0.5` between rows, as padding: `list` lays items out
        // by their own bounds, so an outer margin would be lost.
        let row = div()
            .id(SharedString::from(format!("conv-{}", conv.id)))
            .role(Role::ListItem)
            .aria_label(SharedString::from(tooltip.join(", ")))
            .aria_selected(self.active)
            .mx_1()
            .px_2p5()
            .py_2()
            .rounded(radius::MD)
            .cursor_pointer()
            .when(self.active, |el| el.bg(c.ghost.selected))
            .when(!self.active, |el| el.hover(move |s| s.bg(hover)))
            .when(!self.menu_open, |el| {
                el.tooltip(Tooltip::text(tooltip.join("\n")))
            })
            .on_click(move |_: &ClickEvent, _, cx| {
                let _ = store_panel.update(cx, |p, cx| {
                    p.store
                        .update(cx, |s, cx| s.open_conversation(id.clone(), cx))
                });
            })
            .on_mouse_down(MouseButton::Right, move |e: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                let _ = menu_panel.update(cx, |p, cx| {
                    p.menu = Some((menu_conv.clone(), e.position));
                    window.focus(&p.menu_focus, cx);
                    cx.notify();
                });
            })
            .when_some(self.anchor, |el, anchor| {
                let notify = self.panel.clone();
                el.relative().child(
                    gpui::canvas(
                        move |bounds, window, cx| {
                            // The popover waits for the row's first layout.
                            if anchor.replace(Some(bounds)).is_none() {
                                let panel = notify.clone();
                                window.defer(cx, move |_, cx| {
                                    let _ = panel.update(cx, |_, cx| cx.notify());
                                });
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
            })
            .child(
                h_flex()
                    .items_start()
                    .gap_2()
                    .text_role(TextRole::Ui)
                    .child(
                        div()
                            .flex_none()
                            .w(rems(0.875))
                            .h(rems(1.))
                            .h_flex()
                            .justify_center()
                            .child(glyph(indicator, self.open, &c)),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                h_flex().items_start().gap_2().child(title_el).child(
                                    div().flex_none().child(
                                        Label::new(model::relative_time(&prompt_at))
                                            .role(TextRole::Caption)
                                            .color(TextColor::Muted),
                                    ),
                                ),
                            )
                            .children(meta),
                    ),
            );
        div().py_0p5().child(row).into_any_element()
    }
}

/// The rail glyph: a ring when idle (filled while its tab is open), a dot
/// while running, otherwise the state's icon.
fn glyph(indicator: Indicator, open: bool, c: &nerve_ui::theme::Colors) -> AnyElement {
    let dot = |size: f32, color: gpui::Hsla| {
        div()
            .size(rems(size))
            .rounded_full()
            .bg(color)
            .into_any_element()
    };
    let icon = |name, color: TextColor| {
        Icon::new(name)
            .size(IconSize::XSmall)
            .color(color)
            .into_any_element()
    };
    match indicator {
        Indicator::Idle if open => dot(0.625, c.text.muted),
        Indicator::Idle => div()
            .size(rems(0.75))
            .rounded_full()
            .border_1()
            .border_color(c.text.muted)
            .into_any_element(),
        Indicator::Running => div()
            .size(rems(0.625))
            .rounded_full()
            .bg(c.info.fg)
            .with_animation(
                "running",
                Animation::new(Duration::from_millis(1600))
                    .repeat()
                    .with_easing(pulsating_between(0.35, 1.)),
                |el, t| el.opacity(t),
            )
            .into_any_element(),
        Indicator::ResultReady => dot(0.625, c.success.fg),
        Indicator::NeedsUser => icon(IconName::Bell, Tone::Warning.into()),
        Indicator::AwaitingAsync => icon(IconName::ClockAlert, Tone::Info.into()),
        Indicator::Error => icon(IconName::TriangleAlert, Tone::Destructive.into()),
        Indicator::Aborted => icon(IconName::CircleStop, TextColor::Muted),
        Indicator::Completed => icon(IconName::CircleCheck, TextColor::Muted),
    }
}

/// The second-line label for states the user must act on.
fn status_label(conv: &ConversationSummary, indicator: Indicator) -> Option<(String, TextColor)> {
    match indicator {
        Indicator::NeedsUser => {
            let text = conv
                .pending_input
                .as_ref()
                .map(|p| pending_input_title(&conv.id, p))
                .unwrap_or_default()
                .to_lowercase();
            let label = if text.ends_with("plan ready for review") {
                "Plan"
            } else if text.ends_with("question for you") {
                "Question"
            } else {
                "Approval"
            };
            Some((label.into(), Tone::Warning.into()))
        }
        Indicator::Error => Some(("Failed".into(), Tone::Destructive.into())),
        Indicator::Aborted => Some(("Stopped".into(), TextColor::Muted)),
        _ => None,
    }
}

fn reference_tag(
    label: String,
    r: &Reference,
    matched: bool,
    c: &nerve_ui::theme::Colors,
) -> AnyElement {
    let icon = match (r.kind.as_str(), &r.relationship) {
        ("pull_request", Relationship::Created) => IconName::GitPullRequestCreateArrow,
        ("pull_request", _) => IconName::GitPullRequest,
        ("issue", Relationship::Created) => IconName::CirclePlus,
        ("issue", _) => IconName::CircleDot,
        _ => IconName::Hash,
    };
    h_flex()
        .min_w_0()
        .gap_1()
        .rounded(radius::SM)
        .when(matched, |el| {
            el.px_0p5()
                .bg(c.text.accent.opacity(0.3))
                .text_color(c.text.default)
        })
        .child(
            Icon::new(icon)
                .size(IconSize::XSmall)
                .color(TextColor::Muted),
        )
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .whitespace_nowrap()
                .child(label),
        )
        .into_any_element()
}

/// Character indexes to contiguous byte ranges of `text`.
fn highlight_ranges(text: &str, indexes: &[usize]) -> Vec<std::ops::Range<usize>> {
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
    for (ci, (bi, ch)) in text.char_indices().enumerate() {
        if indexes.binary_search(&ci).is_err() {
            continue;
        }
        let end = bi + ch.len_utf8();
        match ranges.last_mut() {
            Some(last) if last.end == bi => last.end = end,
            _ => ranges.push(bi..end),
        }
    }
    ranges
}
