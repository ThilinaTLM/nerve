//! A Markdown file rendered as a document (`MarkdownFileView`): the
//! transcript's `MarkdownDoc` at reading width, over the file's draft.
//!
//! - Front matter is hidden.
//! - Relative images resolve against the file's project path and load through
//!   the host's [`ResourceLoader`]; they are never read from the client's disk.
//!   Of pictures on the web only badges load (`contracts::badge`), through the
//!   daemon; the others are chips.
//! - A link to another project file emits [`MarkdownFileEvent::OpenFile`];
//!   web links open in the browser.
//! - Text is selectable (the document is one row of `nerve_ui::selection`)
//!   and Copy takes the selection, else the whole text.
//! - Read aloud (`markdown_reader.rs`) highlights and follows its sentence.
//! - Draft changes render after a short pause.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, ClipboardItem, Context, ElementId, EventEmitter, FocusHandle, Focusable,
    FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Pixels, Rems, Render,
    Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Task, Window, div, point,
    px, rems,
};
use nerve_client::contracts::badge::is_badge_address;
use nerve_ui::ActiveTheme;
use nerve_ui::components::Scrollbar;
use nerve_ui::selection::{Pointer, PointerHandler, PointerLayer, RowScope, set_current_row};
use nerve_ui::style::{CONTENT_INSET, StyledExt as _, TextRole, h_flex, radius, v_flex};
use serde::{Deserialize, Serialize};

use super::common;
use super::decode::{decode, decode_badge};
use super::doc_select::DocSelect;
use super::front_matter::{Field, fields};
use super::loader::SharedLoader;
use super::paths::{file_link, resolve_relative, without_front_matter};
use crate::local_storage::LocalStorage;
use crate::markdown::{DocEnv, ImageState, MarkdownDoc, RenderOptions, links};

#[path = "markdown_reader.rs"]
mod reader;

const DEBOUNCE: Duration = Duration::from_millis(150);
const COPIED: Duration = Duration::from_millis(1500);
/// The rendered page's reading widths (`markdown.width` in `LocalStorage`).
const WIDTH_KEY: &str = "markdown.width";
const NARROW_WIDTH: Rems = rems(36.);
const NORMAL_WIDTH: Rems = rems(48.);

/// How wide a rendered Markdown page sits in its pane. Remembered across
/// tabs and restarts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReadingWidth {
    Narrow,
    #[default]
    Normal,
    Full,
}

impl ReadingWidth {
    pub const ALL: [Self; 3] = [Self::Narrow, Self::Normal, Self::Full];

    pub fn label(self) -> &'static str {
        match self {
            Self::Narrow => "Narrow",
            Self::Normal => "Normal",
            Self::Full => "Full",
        }
    }

    fn max_width(self) -> Option<Rems> {
        match self {
            Self::Narrow => Some(NARROW_WIDTH),
            Self::Normal => Some(NORMAL_WIDTH),
            Self::Full => None,
        }
    }

    fn load(cx: &App) -> Self {
        LocalStorage::get(cx, WIDTH_KEY).unwrap_or_default()
    }

    fn store(self, cx: &mut App) {
        LocalStorage::set(cx, WIDTH_KEY, &self);
    }
}

pub enum MarkdownFileEvent {
    /// A link names another project file.
    OpenFile { path: String, line: Option<u32> },
}

type Images = Rc<RefCell<HashMap<String, ImageState>>>;

pub struct MarkdownFileView {
    id: ElementId,
    /// The file's project path, which relative addresses resolve against.
    path: SharedString,
    loader: SharedLoader,
    /// The latest draft, as given.
    draft: String,
    /// What the document shows: the draft without front matter.
    body: String,
    /// The front matter's fields, shown as a card above the document.
    meta: Vec<Field>,
    doc: MarkdownDoc,
    images: Images,
    image_tasks: Vec<Task<()>>,
    env: DocEnv,
    select: DocSelect,
    scroll: ScrollHandle,
    focus: FocusHandle,
    width: ReadingWidth,
    pending: Option<Task<()>>,
    copied: Option<Task<()>>,
    reader: reader::Reader,
}

impl EventEmitter<MarkdownFileEvent> for MarkdownFileView {}

impl Focusable for MarkdownFileView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl MarkdownFileView {
    /// `path` is the file's project-relative path.
    pub fn new(
        path: impl Into<SharedString>,
        text: &str,
        loader: SharedLoader,
        cx: &mut Context<Self>,
    ) -> Self {
        let images: Images = Rc::default();
        let view = cx.weak_entity();
        let path: SharedString = path.into();
        let env = DocEnv {
            page: true,
            open_link: {
                let path = path.clone();
                Rc::new(move |href, cx| match file_link(&path, href) {
                    Some(link) => {
                        view.update(cx, |_, cx| {
                            cx.emit(MarkdownFileEvent::OpenFile {
                                path: link.path,
                                line: link.line,
                            })
                        })
                        .ok();
                    }
                    None => links::open(href, cx),
                })
            },
            image: {
                let images = images.clone();
                Rc::new(move |src, _| {
                    images
                        .borrow()
                        .get(src)
                        .cloned()
                        .unwrap_or(ImageState::Loading)
                })
            },
        };
        let body = without_front_matter(text).to_string();
        let mut this = Self {
            id: ElementId::NamedInteger("markdown-file".into(), cx.entity_id().as_u64()),
            path,
            loader,
            draft: text.to_string(),
            meta: fields(text),
            doc: MarkdownDoc::new(&body, false),
            body,
            images,
            image_tasks: Vec::new(),
            env,
            select: DocSelect::new(),
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            width: ReadingWidth::load(cx),
            pending: None,
            copied: None,
            reader: reader::Reader::new(cx),
        };
        this.load_images(cx);
        this
    }

    pub fn reading_width(&self) -> ReadingWidth {
        self.width
    }

    pub fn set_reading_width(&mut self, width: ReadingWidth, cx: &mut Context<Self>) {
        if self.width != width {
            self.width = width;
            width.store(cx);
        }
        cx.notify();
    }

    /// Shows the draft `text` after a short pause, so typing does not render
    /// on every key.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        if text == self.draft {
            return;
        }
        let text = text.to_string();
        self.pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            this.update(cx, |this, cx| {
                this.pending = None;
                this.apply(text, cx);
            })
            .ok();
        }));
    }

    fn apply(&mut self, text: String, cx: &mut Context<Self>) {
        let body = without_front_matter(&text).to_string();
        if body != self.body {
            self.stop_for_change(cx);
        }
        self.body = body;
        self.meta = fields(&text);
        self.draft = text;
        self.doc.update(&self.body, false);
        // The offsets the selection pointed at may be gone.
        self.select.clear();
        self.load_images(cx);
        cx.notify();
    }

    /// Loads the images again (the files they name changed on disk).
    pub fn reload_images(&mut self, cx: &mut Context<Self>) {
        self.images.borrow_mut().clear();
        self.image_tasks.clear();
        self.load_images(cx);
        cx.notify();
    }

    /// Stops its reading and frees the images' textures; call when the tab closes.
    pub fn release(&mut self, cx: &mut App) {
        self.reader.stop(cx);
        for (_, state) in self.images.borrow_mut().drain() {
            if let ImageState::Ready { image, .. } = state {
                cx.drop_image(image, None);
            }
        }
        self.image_tasks.clear();
    }

    /// Starts loading the pictures the document shows that are not loaded.
    fn load_images(&mut self, cx: &mut Context<Self>) {
        for src in self.doc.image_sources() {
            if self.images.borrow().contains_key(&src) {
                continue;
            }
            let is_badge = is_badge_address(&src);
            let (path, bytes) = if is_badge {
                (src.clone(), self.loader.load_badge(&src, cx))
            } else if let Some(path) = resolve_relative(&self.path, &src) {
                let bytes = self.loader.load(&path, cx);
                (path, bytes)
            } else {
                self.images.borrow_mut().insert(src, ImageState::Failed);
                continue;
            };
            self.images
                .borrow_mut()
                .insert(src.clone(), ImageState::Loading);
            self.image_tasks.push(cx.spawn(async move |this, cx| {
                let state = match bytes.await {
                    Ok(bytes) => cx
                        .background_spawn(async move {
                            if is_badge {
                                decode_badge(&bytes)
                            } else {
                                decode(&bytes)
                            }
                        })
                        .await
                        .map(|d| ImageState::Ready {
                            image: d.image,
                            width: d.width,
                            height: d.height,
                        })
                        .unwrap_or_else(|error| {
                            tracing::debug!("markdown image {path}: {error}");
                            ImageState::Failed
                        }),
                    Err(error) => {
                        tracing::debug!("markdown image {path}: {error:#}");
                        ImageState::Failed
                    }
                };
                this.update(cx, |this, cx| {
                    this.images.borrow_mut().insert(src, state);
                    cx.notify();
                })
                .ok();
            }));
        }
    }

    /// Copies the whole Markdown source.
    pub fn copy_content(&mut self, cx: &mut Context<Self>) {
        self.copy(self.draft.clone(), cx);
    }

    /// Copies the selected part, if any.
    pub fn copy_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.select.selected_text(&self.body, &self.doc) {
            self.copy(text, cx);
        }
    }

    fn copy(&mut self, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.copied = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED).await;
            this.update(cx, |this, cx| {
                this.copied = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn pointer(&mut self, event: Pointer, cx: &mut Context<Self>) -> bool {
        let outcome = self.select.pointer(event);
        if outcome.changed {
            cx.notify();
        }
        outcome.consumed
    }

    fn key(&mut self, event: &KeyDownEvent, window: &Window, cx: &mut Context<Self>) -> bool {
        let key = &event.keystroke;
        let m = &key.modifiers;
        if m.alt {
            return false;
        }
        if m.platform || m.control {
            return match key.key.as_str() {
                "c" if !self.select.is_empty() => {
                    self.copy_selection(cx);
                    true
                }
                "a" => {
                    self.select.select_all(self.body.len());
                    cx.notify();
                    true
                }
                _ => false,
            };
        }
        if key.key == "escape" && self.select.clear() {
            cx.notify();
            return true;
        }
        let page = self.scroll.bounds().size.height * 0.9;
        let step = |delta: Pixels| self.scroll_by(delta);
        match key.key.as_str() {
            "up" => step(px(-48.)),
            "down" => step(px(48.)),
            "pageup" => step(-page),
            "pagedown" => step(page),
            "space" if self.focus.is_focused(window) => step(if m.shift { -page } else { page }),
            "home" => step(px(-1e9)),
            "end" => step(px(1e9)),
            _ => return false,
        }
        cx.notify();
        true
    }

    fn scroll_by(&self, delta: Pixels) {
        let offset = self.scroll.offset();
        let max = self.scroll.max_offset().y;
        let y = (offset.y - delta).clamp(-max, px(0.));
        self.scroll.set_offset(point(offset.x, y));
    }
}

impl Render for MarkdownFileView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        self.select.prepare(&self.scroll, window);
        self.prepare_reading(window, cx);
        let colors = cx.theme().colors.clone();
        // Texts built now join the selection as row 0.
        set_current_row(
            cx,
            Some(RowScope {
                host: self.select.host.clone(),
                row: 0,
            }),
        );
        let document = self.doc.render_in(
            RenderOptions {
                slot: Some(0),
                blocks: Some(self.reader.blocks.clone()),
                ..RenderOptions::default()
            },
            Some(&self.env),
            cx,
        );
        set_current_row(cx, None);
        let empty = self.body.trim().is_empty();

        let view = cx.weak_entity();
        let pointer: PointerHandler = Rc::new(move |event, _, cx| {
            view.update(cx, |this, cx| this.pointer(event, cx))
                .unwrap_or(false)
        });
        let page = div()
            .id((self.id.clone(), "scroll"))
            .size_full()
            .overflow_y_scroll()
            .restrict_scroll_to_axis()
            .track_scroll(&self.scroll)
            .child(
                div()
                    .w_full()
                    .when_some(self.width.max_width(), |el, max| el.max_w(max).mx_auto())
                    .px(CONTENT_INSET)
                    .pt(rems(1.5))
                    .pb(rems(4.))
                    .when(!self.meta.is_empty(), |el| {
                        el.child(meta_card(&self.meta, cx))
                    })
                    .when(!empty, |el| el.child(document)),
            );

        let group: SharedString = format!("markdown-pane-{}", cx.entity_id()).into();
        let reader = self.reader_layer(group.clone(), cx);

        div()
            .id(self.id.clone())
            .group(group)
            .role(Role::Document)
            .aria_label("Rendered Markdown")
            .relative()
            .size_full()
            .min_w_0()
            .overflow_hidden()
            .bg(colors.surface.editor)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.key(event, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .child(PointerLayer::new(page, pointer).host(self.select.host.clone()))
            .child(Scrollbar::new(
                (self.id.clone(), "scrollbar"),
                self.scroll.clone(),
            ))
            .when(empty, |el| {
                el.child(common::message(
                    "Nothing to show",
                    "This file has no visible Markdown.",
                    cx,
                ))
            })
            .children(reader)
    }
}

/// The front matter as a card: field names down the first column, values
/// beside them.
fn meta_card(meta: &[Field], cx: &App) -> impl IntoElement {
    let c = &cx.theme().colors;
    let last = meta.len() - 1;
    v_flex()
        .mb(rems(1.25))
        .rounded(radius::MD)
        .border_1()
        .border_color(c.border.default)
        .overflow_hidden()
        .text_role(TextRole::Ui)
        .children(meta.iter().enumerate().map(|(ix, field)| {
            h_flex()
                .items_start()
                .when(ix < last, |row| {
                    row.border_b_1().border_color(c.border.default)
                })
                .child(
                    div()
                        .w(rems(8.))
                        .flex_none()
                        .self_stretch()
                        .px_3()
                        .py_1p5()
                        .bg(c.surface.card)
                        .border_r_1()
                        .border_color(c.border.default)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.text.muted)
                        .child(field.key.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .px_3()
                        .py_1p5()
                        .text_color(c.text.default)
                        .child(field.value.clone()),
                )
        }))
}

#[cfg(test)]
#[path = "tests/markdown_view.rs"]
mod tests;
