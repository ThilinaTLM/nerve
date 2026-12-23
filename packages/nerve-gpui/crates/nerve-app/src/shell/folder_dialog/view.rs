//! How the dialog looks: a dialog with the places beside the list on a
//! desktop, and a page on a phone, with the places above it and the actions
//! at the bottom.

use std::ops::Range;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, ClickEvent, Context, FontWeight, MouseButton, Rems, Role, SharedString,
    Window, anchored, deferred, div, relative, rems, uniform_list,
};
use nerve_ui::phone::{is_phone, keyboard_open, touch_sizes, visible};
use nerve_ui::prelude::*;
use nerve_ui::style::radius;

use super::rows::{Item, Place};
use super::{Editing, FailureKind, FolderDialog, Reason};
use crate::actions::FocusComposer;
use crate::views::launchpad::ProjectAvatar;

/// The dialog's body, and the header, footer and margins around it.
const BODY_HEIGHT: f32 = 32.;
const BODY_CHROME: f32 = 9.;

/// What a phone's rows, places and buttons keep from the screen's sides.
const PHONE_SIDE: Rems = rems(1.);

impl FolderDialog {
    // ---------- the parts both layouts have ----------

    /// The way to the folder shown, or the field to type another.
    fn path_bar(&self, phone: bool, cx: &mut Context<Self>) -> AnyElement {
        if self.editing == Some(Editing::Search) {
            return h_flex()
                .w_full()
                .gap_1()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(SearchField::new(&self.filter)),
                )
                .child(
                    IconButton::new("folder-search-cancel", IconName::X, "Close search")
                        .size(ControlSize::Large)
                        .on_click(cx.listener(|this, _, window, cx| this.stop_editing(window, cx))),
                )
                .into_any_element();
        }
        if self.editing == Some(Editing::Path) {
            return h_flex()
                .w_full()
                .items_start()
                .gap_1()
                .child(
                    div().flex_1().min_w_0().child(
                        TextInput::new(&self.path_input)
                            // A long path wraps.
                            .max_lines(3.)
                            .error(self.edit_error.clone()),
                    ),
                )
                .child(
                    Button::new("folder-path-go", "Go")
                        .size(beside_field())
                        .style(ButtonStyle::Outlined)
                        .disabled(self.loading.is_some())
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.submit_path(window, cx);
                            cx.notify();
                        })),
                )
                .child(
                    IconButton::new("folder-path-cancel", IconName::X, "Cancel")
                        .size(beside_field())
                        .on_click(cx.listener(|this, _, window, cx| this.stop_editing(window, cx))),
                )
                .into_any_element();
        }
        let size = if phone {
            ControlSize::Large
        } else {
            ControlSize::Medium
        };
        let last = self.crumbs.len().saturating_sub(1);
        let crumbs = self.crumbs.iter().enumerate().map(|(ix, crumb)| {
            let path = crumb.path.clone();
            let current = ix == last;
            h_flex()
                .flex_none()
                .when(ix > 0, |el| {
                    el.child(
                        Icon::new(IconName::ChevronRight)
                            .size(IconSize::XSmall)
                            .color(TextColor::Placeholder),
                    )
                })
                .child(
                    ButtonLike::new(("folder-crumb", ix), crumb.label.clone())
                        .size(size)
                        .when(!current, ButtonLike::muted)
                        .child(
                            div()
                                .whitespace_nowrap()
                                .when(current, |el| el.font_weight(FontWeight::MEDIUM))
                                .child(crumb.label.clone()),
                        )
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.go(Some(path.clone()), Reason::Browse, window, cx)
                        })),
                )
        });
        let busy = self.loading.as_ref().is_some_and(|loading| {
            loading.slow
                && !self
                    .rows
                    .iter()
                    .any(|row| Some(&row.path) == loading.path.as_ref())
        });
        h_flex()
            .w_full()
            .gap_1()
            .when(!phone, |el| {
                el.child(
                    IconButton::new("folder-up", IconName::ArrowUp, "Parent folder")
                        .size(size)
                        .tooltip(Some("Alt+Up".into()))
                        .disabled(self.path().and_then(super::parent).is_none())
                        .on_click(cx.listener(|this, _, window, cx| this.up(window, cx))),
                )
            })
            .child(
                h_flex()
                    .id("folder-crumbs")
                    .flex_1()
                    .min_w_0()
                    .overflow_x_scroll()
                    .track_scroll(&self.crumb_scroll)
                    .children(crumbs),
            )
            .when(busy, |el| el.child(Spinner::new()))
            .child(
                IconButton::new("folder-search", IconName::Search, "Search in this folder")
                    .size(size)
                    .tooltip(None)
                    .on_click(
                        cx.listener(|this, _, window, cx| this.edit(Editing::Search, window, cx)),
                    ),
            )
            .child(
                IconButton::new("folder-more", IconName::Ellipsis, "More")
                    .size(size)
                    .tooltip(None)
                    .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                        this.menu = Some(event.position());
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    fn menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let position = self.menu?;
        let this = cx.weak_entity();
        let act = |run: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            let this = this.clone();
            move |window: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |this, cx| run(this, window, cx));
            }
        };
        let mut entries = vec![
            MenuEntry::item(
                "Type a path",
                act(|this, window, cx| this.edit(Editing::Path, window, cx)),
            )
            .shortcut(shortcut("L")),
            MenuEntry::item(
                "Show hidden folders",
                act(|this, window, cx| this.toggle_hidden(window, cx)),
            )
            .checked(self.show_hidden),
        ];
        // A phone has no list of places beside the folders.
        let top = self.places.iter().find(|place| is_top(place));
        if let Some(top) = top.filter(|_| touch_sizes()) {
            let path = top.path.clone();
            let this = this.clone();
            entries.push(MenuEntry::item(
                format!("Go to {}", top.label),
                move |window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.go(Some(path.clone()), Reason::Browse, window, cx)
                    });
                },
            ));
        }
        let dismiss = this.clone();
        let menu = ContextMenu::new("folder-menu", entries).on_dismiss(move |_, cx| {
            let _ = dismiss.update(cx, |this, cx| {
                this.menu = None;
                cx.notify();
            });
        });
        let menu = div()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.menu = None;
                cx.notify();
            }))
            .child(menu);
        Some(
            deferred(anchored().position(position).snap_to_window().child(menu))
                .with_priority(1)
                .into_any_element(),
        )
    }

    /// The row that names a new folder, above the ones there are.
    fn new_folder(&self, cx: &mut Context<Self>) -> AnyElement {
        h_flex()
            .w_full()
            .items_start()
            .gap_1()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(TextInput::new(&self.name_input).error(self.edit_error.clone())),
            )
            .child(
                Button::new("folder-create", "Create")
                    .size(beside_field())
                    .style(ButtonStyle::Outlined)
                    .disabled(self.loading.is_some())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.submit_name(window, cx);
                        cx.notify();
                    })),
            )
            .child(
                IconButton::new("folder-create-cancel", IconName::X, "Cancel")
                    .size(beside_field())
                    .on_click(cx.listener(|this, _, window, cx| this.stop_editing(window, cx))),
            )
            .into_any_element()
    }

    /// The folders, or why there are none.
    fn list(&self, phone: bool, cx: &mut Context<Self>) -> AnyElement {
        let message = if let Some(failure) = &self.failure {
            Some(self.failure_message(failure, cx))
        } else if let Some(path) = &self.typed {
            Some(self.typed_message(path.clone(), cx))
        } else if self.listing.is_none() {
            let slow = self.loading.as_ref().is_some_and(|loading| loading.slow);
            Some(skeleton(slow, phone, cx))
        } else if self.shown.is_empty() {
            Some(self.empty_message(cx))
        } else {
            None
        };
        if let Some(message) = message {
            return v_flex()
                .size_full()
                .overflow_hidden()
                .child(message)
                .into_any_element();
        }
        let list = uniform_list(
            "folder-list",
            self.shown.len(),
            cx.processor(move |this, range: Range<usize>, _, cx| {
                range
                    .map(|ix| match this.shown[ix] {
                        Item::Group(title, count) => group_row(title, count, phone),
                        Item::Folder(row) => this.folder_row(ix, row, phone, cx),
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.list_scroll)
        // Inside the list, so that it scrolls away.
        .when(phone, |el| el.py_2())
        .size_full();
        div()
            .id("folder-list-box")
            .role(Role::List)
            .aria_label("Folders")
            .relative()
            .size_full()
            .when(!phone, |el| el.px_2())
            .child(list)
            .child(Scrollbar::new(
                "folder-list-scrollbar",
                self.list_scroll.clone(),
            ))
            .into_any_element()
    }

    fn folder_row(&self, ix: usize, row: usize, phone: bool, cx: &mut Context<Self>) -> AnyElement {
        let c = &cx.theme().colors;
        let row = &self.rows[row];
        let searching = !self.query.trim().is_empty();
        let highlighted = !phone
            && ix == self.highlighted
            && matches!(self.editing, None | Some(Editing::Search));
        let (hover, pressed, selected) = (c.ghost.hover, c.ghost.active, c.ghost.selected);
        let card = c.surface.card;
        let name = [
            Some(row.name.to_string()),
            row.project.as_ref().map(|_| "project".to_string()),
            row.git.then(|| "Git repository".to_string()),
            Some(row.detail.to_string()).filter(|detail| !detail.is_empty()),
        ];
        let name: Vec<String> = name.into_iter().flatten().collect();
        let logo = if phone { rems(1.5) } else { rems(1.25) };
        let logo = (row.project.as_ref())
            .map(|id| ProjectAvatar::new(id.clone(), row.name.to_string(), logo));
        let loading = self
            .loading
            .as_ref()
            .is_some_and(|loading| loading.slow && loading.path.as_ref() == Some(&row.path));
        let caption = |text: SharedString| {
            Label::new(text)
                .role(TextRole::Caption)
                .color(TextColor::Muted)
        };
        let path = row.path.clone();
        let name_role = if phone { TextRole::Body } else { TextRole::Ui };
        let line = h_flex()
            .id(("folder-row", ix))
            .role(Role::ListItem)
            .aria_label(SharedString::from(name.join(", ")))
            .aria_selected(highlighted)
            .w_full()
            .h_full()
            .gap(if phone { rems(0.75) } else { rems(0.5) })
            .px(if phone { rems(0.75) } else { rems(0.5) })
            .rounded(radius::MD)
            .when(phone, |el| el.bg(card))
            .text_role(name_role)
            .cursor_pointer()
            .when(highlighted, |el| el.bg(selected))
            .when(!highlighted, |el| el.hover(move |st| st.bg(hover)))
            .active(move |st| st.bg(pressed))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.go(Some(path.clone()), Reason::Browse, window, cx)
            }))
            .children(logo)
            .child(
                div().flex_1().min_w_0().child(
                    Label::new(row.name.clone())
                        .role(name_role)
                        .color(if row.hidden {
                            TextColor::Muted
                        } else {
                            TextColor::Default
                        })
                        .truncate(),
                ),
            )
            .when(!row.detail.is_empty(), |el| {
                el.child(caption(row.detail.clone()))
            })
            // Otherwise their group says so.
            .when(searching && row.project.is_some(), |el| {
                el.child(caption("In Nerve".into()))
            })
            .when(searching && row.git && row.project.is_none(), |el| {
                el.child(caption("Git".into()))
            })
            .map(|el| match (loading, phone) {
                (true, _) => el.child(Spinner::new()),
                (false, true) => el.child(
                    Icon::new(IconName::ChevronRight)
                        .size(IconSize::Small)
                        .color(TextColor::Muted),
                ),
                (false, false) => el,
            });
        div()
            .w_full()
            .h(row_height(phone))
            // The page shows between the filled rows.
            .when(phone, |el| el.px(PHONE_SIDE).py(rems(0.125)))
            .child(line)
            .into_any_element()
    }

    fn failure_message(&self, failure: &super::Failure, cx: &mut Context<Self>) -> AnyElement {
        let icon = match failure.kind {
            FailureKind::NotFound => IconName::CircleQuestionMark,
            FailureKind::Denied => IconName::Lock,
            FailureKind::NotAFolder => IconName::FileText,
            FailureKind::Other(_) => IconName::TriangleAlert,
        };
        let detail = match (&failure.kind, &failure.path) {
            (FailureKind::Other(error), _) => error.clone(),
            (_, Some(path)) => path.clone().into(),
            _ => "".into(),
        };
        let path = failure.path.clone();
        let back = self.listing.as_ref().map(|listing| {
            let name = self.name_of(&listing.path);
            Button::new("folder-failure-back", format!("Back to {}", short(&name)))
                .style(ButtonStyle::Outlined)
                .on_click(cx.listener(|this, _, window, cx| this.leave_failure(window, cx)))
        });
        let retry = Button::new("folder-failure-retry", "Try again").on_click(cx.listener(
            move |this, _, window, cx| this.go(path.clone(), Reason::Browse, window, cx),
        ));
        EmptyState::new(failure.kind.title(), detail)
            .icon(icon)
            .action(h_flex().gap_2().children(back).child(retry))
            .into_any_element()
    }

    /// The filter holds a path: it leads there, or can be pasted.
    fn typed_message(&self, path: String, cx: &mut Context<Self>) -> AnyElement {
        EmptyState::new("Go to this path?", path.clone())
            .icon(IconName::ArrowRight)
            .action(
                Button::new("folder-typed-go", "Go to folder")
                    .style(ButtonStyle::Outlined)
                    .disabled(self.loading.is_some())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.go(Some(path.clone()), Reason::Browse, window, cx)
                    })),
            )
            .into_any_element()
    }

    fn empty_message(&self, cx: &mut Context<Self>) -> AnyElement {
        let query = self.filter.read(cx).text().trim().to_string();
        let hidden = (!self.show_hidden).then(|| {
            Button::new("folder-empty-hidden", "Show hidden folders")
                .on_click(cx.listener(|this, _, window, cx| this.toggle_hidden(window, cx)))
        });
        if query.is_empty() {
            let name = self
                .target()
                .map(|path| self.name_of(path))
                .unwrap_or_default();
            return EmptyState::new(
                "No folders in here",
                format!(
                    "You can open “{}” itself, or make a folder in it.",
                    short(&name)
                ),
            )
            .when_some(hidden, EmptyState::action)
            .into_any_element();
        }
        let naming = self.editing == Some(Editing::NewFolder);
        let create = self.new_name(cx).filter(|_| !naming).map(|name| {
            Button::new("folder-empty-create", format!("Create “{}”", short(&name)))
                .style(ButtonStyle::Outlined)
                .disabled(self.loading.is_some())
                .on_click(
                    cx.listener(move |this, _, window, cx| this.create(name.clone(), window, cx)),
                )
        });
        EmptyState::new(format!("No folder matches “{}”", short(&query)), "")
            .icon(IconName::Search)
            .action(
                h_flex()
                    .flex_wrap()
                    .justify_center()
                    .gap_2()
                    .children(create)
                    .children(hidden),
            )
            .into_any_element()
    }

    /// The main button. It names what it opens, which is also what the
    /// breadcrumbs end with.
    fn open_button(&self, size: ControlSize, cx: &mut Context<Self>) -> ButtonLike {
        let target = self.target();
        let known = target.is_some_and(|path| {
            let index = self.hub.read(cx).index.read(cx);
            index.at_directory(path).is_some()
        });
        let label: SharedString = match target.map(|path| self.name_of(path)) {
            // It is a project already, and this only goes to it.
            Some(name) if known => format!("Go to {name}").into(),
            Some(name) => format!("Open {name}").into(),
            None => "Open".into(),
        };
        ButtonLike::new("folder-open", label.clone())
            .style(ButtonStyle::Solid)
            .size(size)
            .shrink()
            .tooltip(label.clone(), Some(shortcut("Enter")))
            .disabled(target.is_none() || self.loading.is_some())
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .child(label),
            )
            .on_click(cx.listener(|this, _, window, cx| this.open_target(window, cx)))
    }

    fn new_folder_button(&self, size: ControlSize, cx: &mut Context<Self>) -> Button {
        Button::new("folder-new", "New folder")
            .style(ButtonStyle::Outlined)
            .size(size)
            .disabled(self.target().is_none() || self.editing == Some(Editing::NewFolder))
            .on_click(cx.listener(|this, _, window, cx| this.edit(Editing::NewFolder, window, cx)))
    }

    /// Which computer the folders are on.
    fn computer(&self) -> SharedString {
        crate::servers::known()
            .into_iter()
            .find(|server| server.current)
            .map_or("On the computer Nerve runs on".into(), |server| {
                format!("On {}", server.name()).into()
            })
    }

    // ---------- desktop ----------

    fn sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let current = self.path();
        let group = |title: &'static str, projects: bool, cx: &mut Context<Self>| {
            let places = self.places.iter().enumerate();
            let rows: Vec<_> = places
                .filter(|(_, place)| place.projects == projects)
                .map(|(ix, place)| {
                    let path = place.path.clone();
                    let on = current == Some(place.path.as_str());
                    ButtonLike::new(("folder-place", ix), place.label.clone())
                        .full_width()
                        .selected(on)
                        .tooltip(place.path.clone(), None)
                        .child(div().min_w_0().truncate().child(place.label.clone()))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.go(Some(path.clone()), Reason::Browse, window, cx)
                        }))
                })
                .collect();
            (!rows.is_empty()).then(|| {
                v_flex()
                    .gap_px()
                    .child(GroupLabel::new(title).dense())
                    .children(rows)
            })
        };
        let places = group("Places", false, cx);
        let projects = group("Project folders", true, cx);
        v_flex()
            .id("folder-places")
            .role(Role::Navigation)
            .aria_label("Places")
            .flex_none()
            .w(rems(12.))
            .h_full()
            .overflow_y_scroll()
            .gap_3()
            .p_2()
            .border_r_1()
            .border_color(cx.theme().colors.border.variant)
            .children(places)
            .children(projects)
            .into_any_element()
    }

    fn dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let room = visible(window).size.height / window.rem_size() - BODY_CHROME;
        let line = cx.theme().colors.border.variant;
        let body = v_flex()
            // Over the shell's padding: the places and the list reach the
            // dialog's edges.
            .mx(rems(-0.75))
            .my(rems(-0.75))
            // One height, so the dialog stays put from folder to folder.
            .h(rems(room.clamp(10., BODY_HEIGHT)))
            .child(
                div()
                    .flex_none()
                    .px_2()
                    .py_1p5()
                    .border_b_1()
                    .border_color(line)
                    .child(self.path_bar(false, cx)),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_stretch()
                    .child(self.sidebar(cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .when(self.editing == Some(Editing::NewFolder), |el| {
                                el.child(div().flex_none().px_2().pt_2().child(self.new_folder(cx)))
                            })
                            .child(div().flex_1().min_h_0().py_2().child(self.list(false, cx))),
                    ),
            );
        DialogShell::new("folder-dialog", &self.focus, "Open folder")
            .description(self.computer())
            .child(body)
            .footer(self.new_folder_button(ControlSize::Large, cx))
            .footer(div().flex_1())
            .footer(
                Button::new("folder-dialog-cancel", "Cancel")
                    .size(ControlSize::Large)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                h_flex()
                    .max_w(relative(0.5))
                    .min_w_0()
                    .child(self.open_button(ControlSize::Large, cx)),
            )
            .into_any_element()
    }

    // ---------- phone ----------

    /// Places the path and the list do not already lead to. Inside the home
    /// folder there is nothing to add.
    fn place_strip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let current = self.path()?;
        let home = self.home()?;
        if current != home && super::path::child_towards(current, home).is_some() {
            return None;
        }
        let mut places: Vec<_> = (self.places.iter().enumerate())
            .filter(|(_, place)| {
                !is_top(place)
                    && super::parent(&place.path).as_deref() != Some(current)
                    && !self.crumbs.iter().any(|crumb| crumb.path == place.path)
            })
            .collect();
        if places.is_empty() {
            return None;
        }
        places.sort_by_key(|(_, place)| !place.projects);
        Some(
            h_flex()
                .id("folder-places")
                .role(Role::Navigation)
                .aria_label("Places")
                .flex_none()
                .w_full()
                .overflow_x_scroll()
                .gap_2()
                .px(PHONE_SIDE)
                .pt_3()
                .pb_1()
                .children(places.into_iter().map(|(ix, place)| {
                    let path = place.path.clone();
                    Button::new(("folder-place", ix), place.label.clone())
                        .style(ButtonStyle::Soft)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.go(Some(path.clone()), Reason::Browse, window, cx)
                        }))
                }))
                .into_any_element(),
        )
    }

    fn page(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let edges = visible(window);
        let size = window.viewport_size();
        let (left, right) = (edges.left(), size.width - edges.right());
        let typing = keyboard_open(window);
        let header = h_flex()
            .h(rems(3.5))
            .w_full()
            .px_1()
            .gap_1()
            .child(
                IconButton::new("folder-close", IconName::X, "Close")
                    .size(ControlSize::Large)
                    .icon_size(IconSize::Large)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(Label::new("Open folder").weight(FontWeight::MEDIUM))
                    .child(
                        Label::new(self.computer())
                            .role(TextRole::Caption)
                            .color(TextColor::Muted)
                            .truncate(),
                    ),
            );
        let actions = h_flex()
            .w_full()
            .gap_2()
            .px(PHONE_SIDE)
            .py_3()
            .child(self.new_folder_button(ControlSize::Large, cx))
            .child(
                h_flex().flex_1().min_w_0().child(
                    self.open_button(ControlSize::Large, cx)
                        .full_width()
                        .center_content(),
                ),
            );
        v_flex()
            .id("folder-dialog")
            .track_focus(&self.focus)
            .role(Role::Dialog)
            .aria_label("Open folder")
            .size_full()
            .bg(c.surface.editor)
            .text_color(c.text.default)
            .child(
                div()
                    .flex_none()
                    .w_full()
                    .pt(edges.top())
                    .pl(left)
                    .pr(right)
                    .bg(c.surface.chrome)
                    .border_b_1()
                    .border_color(c.border.default)
                    .child(header)
                    .child(
                        div()
                            .px(match self.editing {
                                Some(Editing::Path | Editing::Search) => PHONE_SIDE,
                                // The first name lines up with the rows'.
                                _ => rems(0.5),
                            })
                            .pb_1()
                            .child(self.path_bar(true, cx)),
                    ),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .pl(left)
                    .pr(right)
                    // The keyboard leaves room for the list only. A search
                    // keeps them away without it too: a tap on a result closes
                    // the keyboard, and the result must not move from under it.
                    .children(
                        (!typing && self.editing != Some(Editing::Search))
                            .then(|| self.place_strip(cx))
                            .flatten(),
                    )
                    .when(self.editing == Some(Editing::NewFolder), |el| {
                        el.child(
                            div()
                                .flex_none()
                                .px(PHONE_SIDE)
                                .pt_3()
                                .pb_1()
                                .child(self.new_folder(cx)),
                        )
                    })
                    .child(div().flex_1().min_h_0().child(self.list(true, cx))),
            )
            .child(
                div()
                    .flex_none()
                    .w_full()
                    .pl(left)
                    .pr(right)
                    // Above the home indicator, or on the keyboard.
                    .pb(size.height - edges.bottom())
                    .bg(c.surface.chrome)
                    .border_t_1()
                    .border_color(c.border.default)
                    .child(actions),
            )
            .into_any_element()
    }
}

/// The top of the file system, which the menu offers instead.
fn is_top(place: &Place) -> bool {
    super::parent(&place.path).is_none()
}

/// Every line of the list has this height.
fn row_height(phone: bool) -> Rems {
    if phone { rems(2.5) } else { rems(1.875) }
}

fn group_row(title: &'static str, count: usize, phone: bool) -> AnyElement {
    h_flex()
        .w_full()
        .h(row_height(phone))
        .items_end()
        .px(if phone { PHONE_SIDE } else { rems(0.5) })
        .pb(if phone { rems(0.5) } else { rems(0.25) })
        .child(GroupLabel::new(title).flush().count(count))
        .into_any_element()
}

/// Rows without names, once the first folder takes long.
fn skeleton(slow: bool, phone: bool, cx: &Context<FolderDialog>) -> AnyElement {
    let color = cx.theme().colors.element.background;
    let side = if phone { PHONE_SIDE } else { rems(1.) };
    v_flex()
        .id("folder-loading")
        .role(Role::Status)
        .aria_label("Loading folders")
        .w_full()
        .when(slow, |el| {
            el.children([9., 6., 11., 8., 5., 10., 7.].map(|width| {
                h_flex().h(row_height(phone)).px(side).gap_3().child(
                    div()
                        .h(rems(0.75))
                        .w(rems(width))
                        .rounded(radius::MD)
                        .bg(color),
                )
            }))
        })
        .into_any_element()
}

/// The size of a button that is as high as the [`TextInput`] beside it.
fn beside_field() -> ControlSize {
    if touch_sizes() {
        ControlSize::Medium
    } else {
        ControlSize::Large
    }
}

/// A name for a message or a small button.
fn short(name: &str) -> String {
    const MOST: usize = 24;
    if name.chars().count() <= MOST {
        return name.to_string();
    }
    let start: String = name.chars().take(MOST - 1).collect();
    format!("{start}…")
}

fn shortcut(key: &str) -> SharedString {
    if nerve_ui::platform::Platform::current().is_mac() {
        format!("Cmd+{key}").into()
    } else {
        format!("Ctrl+{key}").into()
    }
}

impl Render for FolderDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let phone = is_phone(window);
        let content = if phone {
            self.page(window, cx)
        } else {
            self.dialog(window, cx)
        };
        div()
            .flex()
            .min_w_0()
            .max_h_full()
            .when(phone, |el| el.size_full())
            .capture_action(cx.listener(Self::on_up))
            .capture_action(cx.listener(Self::on_down))
            .capture_action(cx.listener(Self::on_backspace))
            .capture_action(cx.listener(Self::on_force_submit))
            .on_action(cx.listener(Self::on_escape))
            // Its key would leave the dialog for the composer.
            .on_action(cx.listener(|this, _: &FocusComposer, window, cx| {
                this.edit(Editing::Path, window, cx)
            }))
            .on_key_down(cx.listener(Self::on_key))
            // A tap beside a field puts the keyboard away.
            .when(phone, |el| {
                el.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        if this.editing.is_none() {
                            this.focus_list(window, cx)
                        }
                    }),
                )
            })
            .child(content)
            .children(self.menu(cx))
    }
}
