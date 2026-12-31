//! The phone form of the interface: whether the window has it, the part of
//! the window that is not covered, and bottom sheets.
//!
//! Menus, popovers and dialogs become sheets by themselves, so their owners
//! define them once. Every open sheet is known here ([`sheets`]), so that the
//! browser's Back can close it ([`close_sheets`]).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;
use web_time::Instant;

use gpui::{
    AnyElement, App, Bounds, DispatchPhase, Edges, ElementId, Entity, HitboxBehavior,
    InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, SharedString,
    StatefulInteractiveElement, Styled, TouchDragEvent, TouchPhase, WeakEntity, Window, anchored,
    canvas, deferred, div, point, prelude::FluentBuilder, px, rems,
};

use crate::label::Label;
use crate::motion::{ENTER, SHEET_ENTER, SHEET_LEAVE, STANDARD};
use crate::style::{StyledExt, TextRole};
use crate::theme::ActiveTheme;

/// Windows narrower than this have the phone layout.
pub const PHONE_WIDTH: Pixels = px(640.);
/// Handheld windows lower than this have it too: a phone held sideways.
const LANDSCAPE_HEIGHT: Pixels = px(480.);
/// Whether a low window can be a phone held sideways; on a desktop it is only a
/// low window.
const HANDHELD: bool = cfg!(any(target_family = "wasm", target_os = "android"));
/// The smallest height of something to tap that stands alone, in pixels. Rows
/// as wide as the screen are lower, see [`dense_row_height`]: this is a tool
/// for reading long lists, and a finger hits a wide row easily.
pub const TOUCH_TARGET: Pixels = px(40.);
/// How far a sheet is dragged down before it closes.
const DRAG_TO_CLOSE: Pixels = px(80.);

type Dismiss = Rc<dyn Fn(&mut Window, &mut App)>;
type Watcher = Rc<dyn Fn()>;
type Opener = Rc<dyn Fn()>;

/// Something open that Back closes.
struct Entry {
    id: u64,
    dismiss: Dismiss,
    /// Set for a sheet, which slides away first.
    sheet: Option<WeakEntity<Open>>,
}

thread_local! {
    static TOUCH_SIZES: Cell<bool> = const { Cell::new(false) };
    static SHEETS: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
    static OPENER: RefCell<Option<Opener>> = const { RefCell::new(None) };
    static WATCHER: RefCell<Option<Watcher>> = const { RefCell::new(None) };
    /// A sheet is on its way out, for something that was tapped.
    static LEAVING: Cell<bool> = const { Cell::new(false) };
    static SETTLING: Cell<bool> = const { Cell::new(false) };
    static PAGES: Cell<usize> = const { Cell::new(0) };
    static NEXT: Cell<u64> = const { Cell::new(0) };
}

pub fn is_phone(window: &Window) -> bool {
    let size = window.viewport_size();
    size.width < PHONE_WIDTH || (HANDHELD && size.height < LANDSCAPE_HEIGHT)
}

/// The part of the window outside the keyboard, the notch and the home
/// indicator. Content goes here; only backgrounds reach the window's edges.
pub fn visible(window: &Window) -> Bounds<Pixels> {
    window.fully_visible_bounds()
}

/// What content keeps from the window's bottom where nothing covers it: a
/// screen's rounded corners would cut it off.
const LEAST_BOTTOM: Pixels = px(16.);

/// The margins that keep content clear of the notch, the home indicator, the
/// keyboard and the screen's rounded corners. Every page, sheet and dialog of
/// a phone takes its margins from here; only backgrounds reach further.
pub fn safe_area(window: &Window) -> Edges<Pixels> {
    let size = window.viewport_size();
    let visible = visible(window);
    let covered = size.height - visible.bottom();
    Edges {
        top: visible.top(),
        right: size.width - visible.right(),
        // The keyboard has no corners to keep clear of.
        bottom: if keyboard_open(window) {
            covered
        } else {
            covered.max(LEAST_BOTTOM)
        },
        left: visible.left(),
    }
}

/// Whether the on-screen keyboard takes part of the window. A browser reports
/// it only as a visible part that ends higher; less than any keyboard is the
/// browser's own bars.
pub fn keyboard_open(window: &Window) -> bool {
    const LEAST: Pixels = px(120.);
    let covered = window.viewport_size().height - window.visual_viewport_bounds().bottom();
    window.insets().ime.bottom > px(0.) || covered > LEAST
}

/// Asks for the on-screen keyboard. Call it when an editable field is tapped:
/// Android's Back closes the keyboard and leaves the field focused, so focus
/// alone does not bring it back.
pub fn open_keyboard(window: &Window) {
    window.request_virtual_keyboard();
    // Asked while it is open, Android's keyboard would drop the word being typed.
    if !keyboard_open(window)
        && let Some(open) = OPENER.with_borrow(Clone::clone)
    {
        open();
    }
}

/// Makes [`open_keyboard`] call `open` too, for a platform whose GPUI backend
/// ignores the request (`gpui-mobile`).
pub fn set_keyboard_opener(open: impl Fn() + 'static) {
    OPENER.set(Some(Rc::new(open)));
}

/// Whether controls are drawn large enough for a finger, and what a mouse
/// would reveal on hover is always shown.
pub fn touch_sizes() -> bool {
    TOUCH_SIZES.get()
}

/// Returns whether this changed anything; the caller then refreshes.
pub fn set_touch_sizes(on: bool) -> bool {
    TOUCH_SIZES.replace(on) != on
}

/// How many sheets are open.
pub fn sheets() -> usize {
    SHEETS.with_borrow(Vec::len)
}

/// Closes the `count` sheets opened last.
pub fn close_sheets(count: usize, window: &mut Window, cx: &mut App) {
    let closing: Vec<(Dismiss, Option<WeakEntity<Open>>)> = SHEETS.with_borrow(|sheets| {
        let last = sheets.iter().rev().take(count);
        last.map(|entry| (entry.dismiss.clone(), entry.sheet.clone()))
            .collect()
    });
    for (dismiss, sheet) in closing {
        leave(sheet, move |window, cx| dismiss(window, cx), window, cx);
    }
}

/// Slides the sheet on top away and then runs `then`, which must close it for
/// its owner. Without a sheet it runs `then` now. For what a sheet offers to
/// tap: the action and the next page come when the sheet is gone.
pub fn leave_sheet(
    then: impl FnOnce(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    // A second tap on what is leaving.
    if LEAVING.get() {
        return;
    }
    let sheet = SHEETS.with_borrow(|sheets| sheets.last().and_then(|entry| entry.sheet.clone()));
    leave(sheet, then, window, cx);
}

fn leave(
    sheet: Option<WeakEntity<Open>>,
    then: impl FnOnce(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(sheet) = sheet.and_then(|sheet| sheet.upgrade()) else {
        return then(window, cx);
    };
    let still = cx.reduce_motion();
    let now = cx.background_executor().now();
    let id = sheet.update(cx, |open, _| {
        if open.leaving {
            return None;
        }
        if !still {
            open.leaving = true;
            open.slide = Slide::Leaving {
                from: open.slide.offset(now, open.height),
                since: now,
            };
        }
        Some(open.id)
    });
    // It is on its way already, for something else that was tapped.
    let Some(id) = id else { return };
    if still {
        return then(window, cx);
    }
    // For Back it is gone from now on.
    forget(id);
    LEAVING.set(true);
    changed();
    window.refresh();
    let sheet = sheet.downgrade();
    window
        .spawn(cx, async move |cx| {
            cx.background_executor().timer(SHEET_LEAVE).await;
            LEAVING.set(false);
            let _ = cx.update(|window, cx| {
                then(window, cx);
                // Its owner may show another menu in it.
                let _ = sheet.update(cx, |open, cx| {
                    open.leaving = false;
                    open.slide = Slide::Entering(None);
                    cx.notify();
                });
                window.refresh();
            });
        })
        .detach();
}

fn forget(id: u64) {
    // The thread may be ending.
    let _ = SHEETS.try_with(|sheets| {
        if let Ok(mut sheets) = sheets.try_borrow_mut() {
            sheets.retain(|entry| entry.id != id);
        }
    });
}

/// How many pages lie below the one on screen.
pub fn set_pages(pages: usize) {
    if PAGES.replace(pages) != pages {
        changed();
    }
}

/// How often Back can be used: the pages, and the open sheets over them.
pub fn depth() -> usize {
    PAGES.get() + sheets()
}

/// Runs `watcher` whenever [`depth`] changed.
pub fn watch_depth(watcher: impl Fn() + 'static) {
    WATCHER.set(Some(Rc::new(watcher)));
}

/// Call it when rendering a window's root. A frame's element state is dropped
/// one frame later, so a closed sheet is only known to be gone after another
/// draw; this asks for that draw while a sheet is known.
pub fn settle_sheets(window: &Window) {
    if sheets() == 0 {
        SETTLING.set(false);
    } else if !SETTLING.replace(!SETTLING.get()) {
        window.request_animation_frame();
    }
}

fn changed() {
    if let Some(watcher) = WATCHER.with_borrow(Clone::clone) {
        watcher();
    }
}

/// How far below its place a sheet is drawn.
#[derive(Clone, Copy, Debug)]
enum Slide {
    /// Coming up, from the first frame after its height was measured.
    Entering(Option<Instant>),
    Still,
    Dragged(Pixels),
    /// Let go before it was far enough down to close.
    Returning {
        from: Pixels,
        since: Instant,
    },
    Leaving {
        from: Pixels,
        since: Instant,
    },
}

impl Slide {
    /// `height` is the sheet's, once it is known.
    fn offset(self, now: Instant, height: Option<Pixels>) -> Pixels {
        let part = |since: Instant, time: Duration| {
            (now.saturating_duration_since(since).as_secs_f32() / time.as_secs_f32()).min(1.)
        };
        // Out of sight, on any screen.
        let height = height.unwrap_or(px(10_000.));
        match self {
            Slide::Entering(None) => height,
            Slide::Entering(Some(since)) => height * (1. - ENTER.ease(part(since, SHEET_ENTER))),
            Slide::Still => px(0.),
            Slide::Dragged(by) => by,
            Slide::Returning { from, since } => from * (1. - ENTER.ease(part(since, SHEET_LEAVE))),
            Slide::Leaving { from, since } => {
                from + (height - from).max(px(0.)) * STANDARD.ease(part(since, SHEET_LEAVE))
            }
        }
    }
}

/// Lives as long as the sheet is drawn.
struct Open {
    id: u64,
    slide: Slide,
    height: Option<Pixels>,
    leaving: bool,
}

impl Open {
    fn new() -> Self {
        let id = NEXT.get();
        NEXT.set(id + 1);
        Self {
            id,
            slide: Slide::Entering(None),
            height: None,
            leaving: false,
        }
    }

    /// Where this frame draws the sheet. Asks for another while it moves.
    fn offset(&mut self, window: &Window, cx: &App) -> Pixels {
        let now = cx.background_executor().now();
        if cx.reduce_motion() && matches!(self.slide, Slide::Entering(_)) {
            self.slide = Slide::Still;
        }
        if let Slide::Entering(since @ None) = &mut self.slide
            && self.height.is_some()
        {
            *since = Some(now);
        }
        let offset = self.slide.offset(now, self.height);
        match self.slide {
            Slide::Entering(Some(_)) | Slide::Returning { .. } if offset <= px(0.) => {
                self.slide = Slide::Still;
            }
            Slide::Still | Slide::Dragged(_) => {}
            _ => window.request_animation_frame(),
        }
        offset
    }

    fn register(&self, dismiss: Dismiss, sheet: Option<WeakEntity<Open>>) {
        if self.leaving {
            return;
        }
        let new = SHEETS.with_borrow_mut(|sheets| {
            match sheets.iter_mut().find(|entry| entry.id == self.id) {
                Some(entry) => {
                    entry.dismiss = dismiss;
                    false
                }
                None => {
                    sheets.push(Entry {
                        id: self.id,
                        dismiss,
                        sheet,
                    });
                    true
                }
            }
        });
        if new {
            changed();
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        forget(self.id);
        let _ = WATCHER.try_with(|_| changed());
    }
}

/// Counts something open that is not a sheet as one, so that Back closes it.
/// Call it wherever that is rendered, with its own `id`.
pub(crate) fn register(
    id: &'static str,
    dismiss: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let state = window.use_keyed_state(id, cx, |_, _| Open::new());
    state.read(cx).register(Rc::new(dismiss), None);
}

/// The width of a panel that opens from a button: a phone's sheet is as wide
/// as the screen.
pub fn panel_width(width: gpui::Rems) -> gpui::DefiniteLength {
    if touch_sizes() {
        gpui::relative(1.)
    } else {
        width.into()
    }
}

/// A sheet as large as the window: `content` at the bottom of the visible
/// part, over a scrim that closes it. Place it at the window's origin; most
/// callers want [`floating_sheet`].
pub fn sheet(
    id: impl Into<ElementId>,
    title: Option<SharedString>,
    content: impl IntoElement,
    // Stays below the content while that scrolls.
    footer: Option<AnyElement>,
    dismiss: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id = id.into();
    let state = window.use_keyed_state(
        ElementId::NamedChild(std::sync::Arc::new(id.clone()), "sheet".into()),
        cx,
        |_, _| Open::new(),
    );
    let dismiss: Dismiss = Rc::new(dismiss);
    let weak = state.downgrade();
    (state.read(cx)).register(dismiss.clone(), Some(weak.clone()));
    let offset = state.update(cx, |open, cx| open.offset(window, cx));
    let shown = match state.read(cx).height {
        Some(height) if height > px(0.) => (1. - offset / height).clamp(0., 1.),
        _ if offset > px(0.) => 0.,
        _ => 1.,
    };
    let measured = state.clone();
    let size = window.viewport_size();
    let safe = safe_area(window);
    let visible = visible(window);
    let c = cx.theme().colors.clone();
    let on_scrim = dismiss.clone();
    let titled = title.is_some();
    div()
        .id(id)
        .occlude()
        .w(size.width)
        .h(size.height)
        .v_flex()
        .justify_end()
        .overflow_hidden()
        .bg(c.scrim.opacity(shown))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, cx| {
            let dismiss = on_scrim.clone();
            leave(
                Some(weak.clone()),
                move |window, cx| dismiss(window, cx),
                window,
                cx,
            )
        })
        .child(
            div()
                .id("sheet")
                .occlude()
                .relative()
                .top(offset)
                .w_full()
                .max_h(visible.size.height * 0.85 + safe.bottom)
                .pb(safe.bottom + px(8.))
                .pl(safe.left)
                .pr(safe.right)
                .v_flex()
                // The page's own colour, so that cards look as they do there.
                .bg(c.surface.editor)
                .border_t_1()
                .border_color(c.border.default)
                .rounded_t(px(16.))
                .on_click(|_, _, cx| cx.stop_propagation())
                // A sheet comes up by its own height, known after its layout.
                .child(
                    canvas(
                        move |bounds, window, cx| {
                            let height = bounds.size.height;
                            let first = measured.update(cx, |open, _| {
                                open.height.replace(height).is_none()
                                    && matches!(open.slide, Slide::Entering(_))
                            });
                            if first {
                                window.request_animation_frame();
                            }
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
                .child(grabber(state, dismiss, cx))
                .when_some(title, |el, title| {
                    el.child(
                        div()
                            .flex_none()
                            .px_4()
                            .pb_2()
                            .child(Label::new(title).role(TextRole::Heading).truncate()),
                    )
                })
                .when(!titled, |el| el.child(div().h(px(2.)).flex_none()))
                .child(
                    div()
                        .id("sheet-content")
                        .min_h_0()
                        .w_full()
                        .v_flex()
                        .overflow_y_scroll()
                        .child(content),
                )
                .children(footer.map(|footer| div().flex_none().w_full().child(footer))),
        )
        .into_any_element()
}

/// [`sheet`] over everything else in the window.
pub fn floating_sheet(
    id: impl Into<ElementId>,
    title: Option<SharedString>,
    content: impl IntoElement,
    dismiss: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let sheet = sheet(id, title, content, None, dismiss, window, cx);
    deferred(anchored().position(point(px(0.), px(0.))).child(sheet))
        .with_priority(2)
        .into_any_element()
}

/// The bar at a sheet's top, by which it is dragged down to close it.
fn grabber(state: Entity<Open>, dismiss: Dismiss, cx: &App) -> impl IntoElement {
    let line = cx.theme().colors.border.default;
    div()
        .relative()
        .flex_none()
        .w_full()
        .h(px(26.))
        .h_flex()
        .justify_center()
        .child(div().w(px(36.)).h(px(4.)).rounded_full().bg(line))
        .child(
            canvas(
                |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |_, hitbox, window, cx| {
                    let ours = window.use_keyed_state("grabbed", cx, |_, _| false);
                    window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                        if phase != DispatchPhase::Bubble {
                            return;
                        }
                        if event.phase == TouchPhase::Started {
                            let on = hitbox.is_hovered(window);
                            ours.write(cx, on);
                            if on {
                                crate::touch::claim(window, cx);
                            }
                            return;
                        }
                        if !*ours.read(cx) {
                            return;
                        }
                        let by = (event.position.y - event.start_position.y).max(px(0.));
                        let ended = event.phase != TouchPhase::Moved;
                        let now = cx.background_executor().now();
                        state.update(cx, |open, cx| {
                            if open.leaving {
                                return;
                            }
                            open.slide = match ended {
                                true if !cx.reduce_motion() => Slide::Returning {
                                    from: by,
                                    since: now,
                                },
                                true => Slide::Still,
                                false => Slide::Dragged(by),
                            };
                            cx.notify();
                        });
                        if event.phase == TouchPhase::Ended && by > DRAG_TO_CLOSE {
                            let dismiss = dismiss.clone();
                            leave(
                                Some(state.downgrade()),
                                move |window, cx| dismiss(window, cx),
                                window,
                                cx,
                            );
                        }
                        window.refresh();
                        cx.stop_propagation();
                    });
                },
            )
            .absolute()
            .inset_0(),
        )
}

/// Room to leave between a menu and the window's edges: none on a phone,
/// where the menu is a sheet.
pub fn menu_margin(window: &Window) -> Pixels {
    if is_phone(window) { px(0.) } else { px(8.) }
}

/// The height of a row in a menu or list, larger for a finger.
pub fn row_height() -> gpui::Rems {
    if touch_sizes() { rems(2.25) } else { rems(1.5) }
}

/// The height of a dense list's row, such as a file tree's, whose height on
/// the desktop is `height`.
pub fn dense_row_height(height: gpui::Rems) -> gpui::Rems {
    if touch_sizes() { rems(2.) } else { height }
}

#[cfg(test)]
#[path = "tests/phone.rs"]
mod tests;
