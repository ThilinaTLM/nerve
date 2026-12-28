//! The reusable tree over 100,000 synthetic rows (`NERVE_GPUI_TREE_PREVIEW=1`),
//! run without a daemon. Folders load a moment after expanding (one of them
//! fails once, to show the retry row); the buttons start a rename or a new
//! file or folder, collapse everything, and fold chains of single-child
//! folders. Drag rows onto folders to see the drop surfaces; drops only log.
//!
//! `NERVE_GPUI_TREE_PREVIEW=reorder` shows the tree's reordering instead, over
//! a small list that the moves really change: drag rows between, onto and
//! below others, or move the cursor row with Alt+arrows.
//!
//! Generic on purpose: nothing here is about files or git.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use anyhow::Result;
use gpui::prelude::*;
use gpui::{
    App, AppContext, Bounds, Context, Entity, IntoElement, ParentElement, Render, SharedString,
    Styled, TitlebarOptions, Window, WindowBounds, WindowOptions, div, px, rems, size,
};
use gpui_platform::application;
use nerve_ui::components::tree::{
    DropEffect, DropTarget, EditTarget, NodeSpec, ReorderConfig, ReorderZone, RowKind, TreeEvent,
    TreeView,
};
use nerve_ui::prelude::*;
use nerve_ui::{Assets, Theme, ThemeId};

const GROUPS: u32 = 100;
const SUBS: u32 = 10;
const LEAVES: u32 = 100;

const SECTION: u32 = 1;
const GROUP_BASE: u32 = 10_000;
const SUB_BASE: u32 = 100_000;
const LEAF_BASE: u32 = 1_000_000;
const CREATED_BASE: u32 = 100_000_000;
/// The folder whose first load fails.
const FAILING: u32 = SUB_BASE + 30;

pub fn run(theme: ThemeId, window_size: (f32, f32)) -> Result<()> {
    if std::env::var("NERVE_GPUI_TREE_PREVIEW").is_ok_and(|v| v == "reorder") {
        launch(theme, window_size, |_, cx| cx.new(ReorderPreview::new))
    } else {
        launch(theme, window_size, |_, cx| cx.new(Preview::new))
    }
}

fn launch<V: Render + 'static>(
    theme: ThemeId,
    window_size: (f32, f32),
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> Result<()> {
    application().with_assets(Assets).run(move |cx: &mut App| {
        if let Err(e) = nerve_ui::load_fonts(cx) {
            tracing::error!("loading fonts: {e:#}");
        }
        cx.set_global(Theme::new(theme));
        nerve_ui::text_area::bind_keys(cx);
        nerve_ui::prelude::bind_modal_keys(cx);
        nerve_ui::components::tree::bind_keys(cx);
        crate::actions::bind_keys(cx);

        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(window_size.0), px(window_size.1)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Nerve".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            build,
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
    Ok(())
}

/// The synthetic data, plus what the user created and renamed.
#[derive(Default)]
struct Data {
    created: HashMap<Option<u32>, Vec<(u32, String, bool)>>,
    renamed: HashMap<u32, String>,
    failing: HashSet<u32>,
    next_id: u32,
}

impl Data {
    fn name(&self, id: u32) -> String {
        if let Some(name) = self.renamed.get(&id) {
            return name.clone();
        }
        match id {
            SECTION => "Pinned".into(),
            2 => "README.md".into(),
            3 => "Cargo.toml".into(),
            4 => ".gitignore".into(),
            GROUP_BASE..SUB_BASE => format!("group-{:03}", id - GROUP_BASE),
            SUB_BASE..LEAF_BASE => format!("sub-{}", (id - SUB_BASE) % SUBS),
            LEAF_BASE..CREATED_BASE => {
                let n = id - LEAF_BASE;
                let ext = if n.is_multiple_of(7) { "md" } else { "rs" };
                format!("item-{:03}.{ext}", n % LEAVES)
            }
            _ => self
                .created
                .values()
                .flatten()
                .find(|(i, ..)| *i == id)
                .map_or_else(|| id.to_string(), |(_, n, _)| n.clone()),
        }
    }

    fn children(&self, parent: Option<u32>) -> Vec<NodeSpec<u32>> {
        let spec = |id: u32, branch: bool| {
            let name = self.name(id);
            if branch {
                NodeSpec::unloaded_branch(id, name)
            } else {
                NodeSpec::leaf(id, name)
            }
        };
        let mut out: Vec<NodeSpec<u32>> = self
            .created
            .get(&parent)
            .into_iter()
            .flatten()
            .map(|(id, _, branch)| spec(*id, *branch))
            .collect();
        match parent {
            None => {
                out.push(NodeSpec::section(SECTION, self.name(SECTION)));
                out.extend((0..GROUPS).map(|g| spec(GROUP_BASE + g, true)));
            }
            Some(SECTION) => out.extend((2..=4).map(|id| spec(id, false))),
            Some(id @ GROUP_BASE..SUB_BASE) => {
                let g = id - GROUP_BASE;
                out.extend((0..SUBS).map(|s| spec(SUB_BASE + g * SUBS + s, true)));
            }
            Some(id @ SUB_BASE..LEAF_BASE) => {
                let sub = id - SUB_BASE;
                out.extend((0..LEAVES).map(|i| spec(LEAF_BASE + sub * LEAVES + i, false)));
            }
            Some(_) => {}
        }
        out
    }
}

struct Preview {
    tree: Entity<TreeView<u32>>,
    fold: bool,
    log: SharedString,
}

impl Preview {
    fn new(cx: &mut Context<Self>) -> Self {
        let data = Rc::new(RefCell::new(Data {
            failing: HashSet::from([FAILING]),
            next_id: CREATED_BASE,
            ..Default::default()
        }));
        let validate_data = data.clone();
        let tree = cx.new(|cx| {
            TreeView::new(
                "tree-preview",
                |row, state, _window, cx| {
                    let c = cx.theme().colors.clone();
                    let kind_icon = match (&row.kind, row.expanded) {
                        (RowKind::Section, _) => None,
                        (RowKind::Branch, true) | (RowKind::Create { branch: true, .. }, _) => {
                            Some(IconName::FolderOpen)
                        }
                        (RowKind::Branch, false) => Some(IconName::Folder),
                        _ => Some(IconName::File),
                    };
                    let name = if let Some(edit) = &state.edit {
                        edit.element()
                    } else {
                        let mut parts: Vec<SharedString> = row
                            .folded
                            .iter()
                            .map(|s| SharedString::from(s.label.to_string()))
                            .collect();
                        parts.push(SharedString::from(row.label.to_string()));
                        let text = parts.join(" / ");
                        let section = matches!(row.kind, RowKind::Section);
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .when(section, |el| {
                                el.font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(c.text.muted)
                            })
                            .child(text)
                            .into_any_element()
                    };
                    h_flex()
                        .w_full()
                        .gap_1p5()
                        .children(if state.loading {
                            Some(Spinner::new().into_any_element())
                        } else {
                            kind_icon.map(|i| Icon::new(i).into_any_element())
                        })
                        .child(name)
                        .into_any_element()
                },
                cx,
            )
            .can_drop(|target, items| match target {
                DropTarget::Row(t) if !items.items.contains(t) => DropEffect::Move,
                DropTarget::Root => DropEffect::Move,
                _ => DropEffect::None,
            })
            .validate_edit(move |target, text| {
                if text.contains('/') {
                    return Some("A name cannot contain “/”.".into());
                }
                let data = validate_data.borrow();
                let (parent, skip) = match target {
                    EditTarget::Create { parent, .. } => (*parent, None),
                    EditTarget::Rename(k) => (None, Some(*k)),
                };
                // Rename's siblings are not known here; check created ones.
                let clash = data
                    .created
                    .get(&parent)
                    .into_iter()
                    .flatten()
                    .any(|(id, n, _)| n == text && Some(*id) != skip);
                clash.then(|| SharedString::from(format!("“{text}” already exists.")))
            })
            .dimmed(move |k| *k >= LEAF_BASE && *k % 13 == 0)
        });
        let data_for_events = data.clone();
        cx.subscribe(&tree, move |this, tree, event: &TreeEvent<u32>, cx| {
            this.on_event(&tree, event, &data_for_events, cx)
        })
        .detach();
        tree.update(cx, |t, cx| {
            let roots = data.borrow().children(None);
            t.update_model(cx, |m| {
                m.set_children(None, roots);
                m.expand(&SECTION);
            });
        });
        Self {
            tree,
            fold: false,
            log: "Click a folder to expand it; use the buttons to rename or create.".into(),
        }
    }

    fn on_event(
        &mut self,
        tree: &Entity<TreeView<u32>>,
        event: &TreeEvent<u32>,
        data: &Rc<RefCell<Data>>,
        cx: &mut Context<Self>,
    ) {
        match event {
            TreeEvent::LoadChildren(key) => self.load(*key, tree, data, cx),
            TreeEvent::Retry(Some(key)) => tree.update(cx, |t, cx| {
                // Back to loading (the folder's icon spins); the tree asks again.
                t.update_model(cx, |m| {
                    m.set_placeholder(Some(key), None);
                    m.request_load(key);
                })
            }),
            TreeEvent::EditCommitted { target, text } => {
                let parent = match target {
                    EditTarget::Rename(k) => {
                        data.borrow_mut().renamed.insert(*k, text.clone());
                        tree.read(cx).model().parent(k).copied()
                    }
                    EditTarget::Create { parent, branch } => {
                        let mut data = data.borrow_mut();
                        data.next_id += 1;
                        let id = data.next_id;
                        data.created
                            .entry(*parent)
                            .or_default()
                            .push((id, text.clone(), *branch));
                        *parent
                    }
                };
                let children = data.borrow().children(parent);
                tree.update(cx, |t, cx| {
                    t.update_model(cx, |m| m.set_children(parent.as_ref(), children))
                });
                self.log = format!("committed “{text}”").into();
            }
            TreeEvent::EditCancelled(_) => self.log = "edit cancelled".into(),
            TreeEvent::Activate(k) => self.log = format!("activate {k}").into(),
            TreeEvent::Secondary(k) => self.log = format!("secondary {k}").into(),
            TreeEvent::ContextMenu {
                target, selection, ..
            } => self.log = format!("context menu on {target:?}, selection {selection:?}").into(),
            TreeEvent::Drop {
                target,
                items,
                effect,
            } => self.log = format!("drop {} items on {target:?} ({effect:?})", items.len()).into(),
            TreeEvent::DropExternal { target, paths } => {
                self.log = format!("drop {} files on {target:?}", paths.len()).into()
            }
            TreeEvent::SelectionChanged
            | TreeEvent::ExpansionChanged
            | TreeEvent::Retry(None)
            | TreeEvent::Reorder { .. } => {}
        }
        cx.notify();
    }

    fn load(
        &mut self,
        key: u32,
        tree: &Entity<TreeView<u32>>,
        data: &Rc<RefCell<Data>>,
        cx: &mut Context<Self>,
    ) {
        let tree = tree.clone();
        let data = data.clone();
        cx.spawn(async move |_, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(250))
                .await;
            let failed = data.borrow_mut().failing.remove(&key);
            let children = data.borrow().children(Some(key));
            tree.update(cx, |t, cx| {
                t.update_model(cx, |m| {
                    if failed {
                        m.set_placeholder(
                            Some(&key),
                            Some(nerve_ui::components::tree::Placeholder::Error(
                                "Could not read this folder.".into(),
                            )),
                        );
                    } else {
                        m.set_children(Some(&key), children);
                    }
                })
            });
        })
        .detach();
    }
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        let tree = self.tree.clone();
        let button = |id: &'static str, label: &'static str| Button::new(id, label);
        let rename = {
            let tree = tree.clone();
            button("rename", "Rename").on_click(move |_, window, cx| {
                tree.update(cx, |t, cx| {
                    if let Some(k) = t.model().cursor().copied() {
                        t.begin_rename(&k, window, cx);
                    }
                })
            })
        };
        let create = |id: &'static str, label: &'static str, branch: bool| {
            let tree = tree.clone();
            button(id, label).on_click(move |_, window, cx| {
                tree.update(cx, |t, cx| {
                    let cursor = t.model().cursor().copied();
                    let parent = cursor.map(|k| {
                        if t.model().kind(&k).is_some_and(|n| {
                            !matches!(n, nerve_ui::components::tree::NodeKind::Leaf)
                        }) {
                            k
                        } else {
                            t.model().parent(&k).copied().unwrap_or(k)
                        }
                    });
                    t.begin_create(parent, branch, window, cx);
                })
            })
        };
        let collapse = {
            let tree = tree.clone();
            button("collapse", "Collapse all").on_click(move |_, _, cx| {
                tree.update(cx, |t, cx| {
                    t.update_model(cx, |m| {
                        m.collapse_all();
                        m.expand(&SECTION);
                    })
                })
            })
        };
        let expand = {
            let tree = tree.clone();
            button("expand", "Expand selected").on_click(move |_, _, cx| {
                tree.update(cx, |t, cx| {
                    if let Some(k) = t.model().cursor().copied() {
                        t.update_model(cx, |m| m.expand_recursive(&k));
                    }
                })
            })
        };
        let fold = {
            let tree = tree.clone();
            let this = cx.weak_entity();
            let on = self.fold;
            button("fold", "Fold single-child folders")
                .selected(on)
                .on_click(move |_, _, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.fold = !this.fold;
                        let fold = this.fold;
                        tree.update(cx, |t, cx| {
                            t.update_model(cx, |m| m.set_fold_single_children(fold))
                        });
                    });
                })
        };
        let _ = window;
        v_flex()
            .key_context("Workspace")
            .on_action(|_: &crate::actions::FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &crate::actions::FocusPrevious, window, cx| window.focus_prev(cx))
            .size_full()
            .font_family(nerve_ui::style::FONT_SANS)
            .bg(c.surface.chrome)
            .text_color(c.text.default)
            .child(
                h_flex()
                    .flex_none()
                    .gap_1()
                    .p_2()
                    .child(create("new-file", "New file", false))
                    .child(create("new-folder", "New folder", true))
                    .child(rename)
                    .child(expand)
                    .child(collapse)
                    .child(fold),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .mx_2()
                    .w(rems(26.))
                    .border_1()
                    .border_color(c.border.default)
                    .rounded_md()
                    .child(self.tree.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .px_2()
                    .py_1()
                    .text_role(TextRole::Caption)
                    .text_color(c.text.muted)
                    .child(self.log.clone()),
            )
    }
}

/// One row of the reorder preview: sibling order is the list order.
struct Item {
    id: u32,
    name: &'static str,
    parent: Option<u32>,
    folder: bool,
}

/// A small mutable list for trying the tree's reordering.
struct ReorderPreview {
    tree: Entity<TreeView<u32>>,
    items: Rc<RefCell<Vec<Item>>>,
    log: SharedString,
}

impl ReorderPreview {
    fn new(cx: &mut Context<Self>) -> Self {
        let item = |id, name, parent, folder| Item {
            id,
            name,
            parent,
            folder,
        };
        let items = Rc::new(RefCell::new(vec![
            item(1, "Servers", None, true),
            item(2, "api", Some(1), false),
            item(3, "web", Some(1), false),
            item(4, "worker", Some(1), false),
            item(5, "Tools", None, true),
            item(6, "lint", Some(5), false),
            item(7, "format", Some(5), false),
            item(8, "Scratch", None, true),
            item(9, "db-migrate", None, false),
            item(10, "seed", None, false),
        ]));
        let names = items.clone();
        let rules = items.clone();
        let tree = cx.new(|cx| {
            TreeView::new(
                "reorder-preview",
                move |row, _state, _window, _cx| {
                    let name = row
                        .key
                        .and_then(|k| names.borrow().iter().find(|i| i.id == k).map(|i| i.name));
                    h_flex()
                        .w_full()
                        .gap_1p5()
                        .child(Icon::new(match (&row.kind, row.expanded) {
                            (RowKind::Branch, true) => IconName::FolderOpen,
                            (RowKind::Branch, false) => IconName::Folder,
                            _ => IconName::File,
                        }))
                        .child(name.unwrap_or_default())
                        .into_any_element()
                },
                cx,
            )
            .disclosure(false)
            .reorder(ReorderConfig::new(move |sources, target, _zone| {
                // Not onto itself or into its own subtree.
                let items = rules.borrow();
                let inside = |mut at: Option<u32>, of: u32| {
                    while let Some(id) = at {
                        if id == of {
                            return true;
                        }
                        at = items.iter().find(|i| i.id == id).and_then(|i| i.parent);
                    }
                    false
                };
                !sources.iter().any(|s| inside(target.copied(), *s))
            }))
        });
        let mut this = Self {
            tree,
            items,
            log: "Drag rows, or select one and press Alt+arrows.".into(),
        };
        this.rebuild(cx);
        cx.subscribe(&this.tree.clone(), |this, _, event: &TreeEvent<u32>, cx| {
            if let TreeEvent::Reorder {
                sources,
                target,
                zone,
            } = event
            {
                this.log = format!("move {sources:?} {zone:?} {target:?}").into();
                this.apply(sources, *target, *zone);
                this.rebuild(cx);
                if let (Some(t), ReorderZone::Inside) = (target, zone) {
                    this.tree.update(cx, |tree, cx| {
                        tree.update_model(cx, |m| {
                            m.expand(t);
                        })
                    });
                }
                cx.notify();
            }
        })
        .detach();
        this
    }

    fn apply(&mut self, sources: &[u32], target: Option<u32>, zone: ReorderZone) {
        let mut items = self.items.borrow_mut();
        let (moved, mut rest): (Vec<Item>, Vec<Item>) =
            items.drain(..).partition(|i| sources.contains(&i.id));
        let parent = match (target, zone) {
            (Some(t), ReorderZone::Before | ReorderZone::After) => {
                rest.iter().find(|i| i.id == t).and_then(|i| i.parent)
            }
            _ => target,
        };
        let at = match (target, zone) {
            (Some(t), ReorderZone::Before) => rest.iter().position(|i| i.id == t),
            (Some(t), ReorderZone::After) => rest.iter().position(|i| i.id == t).map(|p| p + 1),
            _ => None,
        }
        .unwrap_or(rest.len());
        let moved = moved.into_iter().map(|i| Item { parent, ..i });
        rest.splice(at..at, moved);
        *items = rest;
    }

    /// Pushes the list into the tree, twice so moved folders find their parents.
    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let items = self.items.borrow();
        let specs = |parent: Option<u32>| -> Vec<NodeSpec<u32>> {
            items
                .iter()
                .filter(|i| i.parent == parent)
                .map(|i| {
                    if i.folder {
                        NodeSpec::branch(i.id, i.name)
                    } else {
                        NodeSpec::leaf(i.id, i.name)
                    }
                })
                .collect()
        };
        self.tree.update(cx, |tree, cx| {
            tree.update_model(cx, |m| {
                for _ in 0..2 {
                    m.set_children(None, specs(None));
                    for i in items.iter().filter(|i| i.folder) {
                        m.set_children(Some(&i.id), specs(Some(i.id)));
                    }
                }
            })
        });
    }
}

impl Render for ReorderPreview {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let c = cx.theme().colors.clone();
        v_flex()
            .key_context("Workspace")
            .size_full()
            .font_family(nerve_ui::style::FONT_SANS)
            .bg(c.surface.chrome)
            .text_color(c.text.default)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .m_2()
                    .w(rems(26.))
                    .border_1()
                    .border_color(c.border.default)
                    .rounded_md()
                    .child(self.tree.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .px_2()
                    .py_1()
                    .text_role(TextRole::Caption)
                    .text_color(c.text.muted)
                    .child(self.log.clone()),
            )
    }
}
