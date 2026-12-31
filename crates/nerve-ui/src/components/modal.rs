//! Modal dialogs: one window-level layer ([`ModalLayer`]) that any view can
//! open, and [`DialogShell`], the frame every dialog uses (the ui-kit's
//! `dialog-shell`: header with title, description and close; body; footer).
//!
//! The layer dims the window, blocks the mouse below it, keeps Tab inside
//! the dialog, closes on Escape (and, unless turned off, on a click outside)
//! and gives focus back to where it was when it closes.

use std::rc::Rc;
use std::time::Duration;
use web_time::Instant;

use gpui::{
    AnyElement, AnyView, App, AppContext, ElementId, Entity, FocusHandle, Focusable, FontWeight,
    Global, InteractiveElement, IntoElement, KeyBinding, MouseButton, ParentElement, Pixels,
    Render, RenderOnce, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    Window, actions, anchored, canvas, deferred, div, linear_color_stop, linear_gradient, point,
    prelude::FluentBuilder, px, rems,
};

use crate::components::{Button, IconButton, Scrollbar};
use crate::icon::IconName;
use crate::motion::{ENTER, SHEET_ENTER, SHEET_LEAVE, STANDARD};
use crate::style::{ControlSize, Elevation, StyledExt, TextRole};
use crate::theme::ActiveTheme;
use crate::window_frame::{CornersExt, FrameGeometry};

actions!(modal, [Cancel, FocusNextInModal, FocusPreviousInModal]);

const KEY_CONTEXT: &str = "Modal";
pub(crate) const POPOVER_KEY_CONTEXT: &str = "NervePopover";

/// Escape closes dialogs and popovers; Tab and Shift+Tab cycle within a
/// dialog.
pub fn bind_keys(cx: &mut App) {
    let ctx = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("escape", Cancel, ctx),
        KeyBinding::new("escape", Cancel, Some(POPOVER_KEY_CONTEXT)),
        KeyBinding::new("tab", FocusNextInModal, ctx),
        KeyBinding::new("shift-tab", FocusPreviousInModal, ctx),
    ]);
}

type CloseHandler = Rc<dyn Fn(&mut Window, &mut App)>;

struct Active {
    view: AnyView,
    /// The dialog's own focus handle; Tab never leaves it.
    focus: FocusHandle,
    /// Focused before the dialog opened, restored when it closes.
    restore: Option<FocusHandle>,
    dismiss_outside: bool,
    page_on_phone: bool,
    on_close: Option<CloseHandler>,
    /// When the first frame showed it, on a phone.
    shown: Option<Instant>,
}

/// A closed dialog that a phone still shows on its way out.
struct Leaving {
    view: AnyView,
    page: bool,
    since: Instant,
}

/// The open dialog, if any. Render [`ModalLayer::render`] once at the root
/// of each window.
#[derive(Default)]
pub struct ModalLayer {
    active: Option<Active>,
    leaving: Option<Leaving>,
}

impl Global for ModalLayer {}

/// How a dialog opened with [`ModalLayer::open`] behaves.
#[derive(Default)]
pub struct ModalOptions {
    /// Keep the dialog open on a click outside it (forms with input).
    pub keep_on_outside_click: bool,
    /// Runs after the dialog closed by any route.
    pub on_close: Option<CloseHandler>,
}

impl ModalLayer {
    /// Opens `view` (replacing any open dialog) and focuses it.
    pub fn open<V: Render + Focusable>(
        view: Entity<V>,
        options: ModalOptions,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus = view.focus_handle(cx);
        let restore = match cx.try_global::<Self>().and_then(|l| l.active.as_ref()) {
            Some(open) => open.restore.clone(),
            None => window.focused(cx),
        };
        let layer = cx.default_global::<Self>();
        layer.leaving = None;
        layer.active = Some(Active {
            view: view.into(),
            focus: focus.clone(),
            restore,
            dismiss_outside: !options.keep_on_outside_click,
            page_on_phone: false,
            on_close: options.on_close,
            shown: None,
        });
        window.focus(&focus, cx);
        window.refresh();
    }

    /// [`Self::open`] for a dialog that is a page on a phone: there the view
    /// gets the whole window instead of floating in it, and keeps its content
    /// inside [`crate::phone::visible`] itself.
    pub fn open_page<V: Render + Focusable>(
        view: Entity<V>,
        options: ModalOptions,
        window: &mut Window,
        cx: &mut App,
    ) {
        Self::open(view, options, window, cx);
        if let Some(active) = &mut cx.global_mut::<Self>().active {
            active.page_on_phone = true;
        }
    }

    /// Closes the open dialog and returns focus.
    pub fn close(window: &mut Window, cx: &mut App) {
        let Some(active) = cx
            .try_global::<Self>()
            .is_some_and(|l| l.active.is_some())
            .then(|| cx.global_mut::<Self>().active.take())
            .flatten()
        else {
            return;
        };
        if crate::phone::is_phone(window) && !cx.reduce_motion() {
            let since = cx.background_executor().now();
            cx.global_mut::<Self>().leaving = Some(Leaving {
                view: active.view.clone(),
                page: active.page_on_phone,
                since,
            });
        }
        if let Some(restore) = &active.restore {
            window.focus(restore, cx);
        }
        if let Some(on_close) = &active.on_close {
            on_close(window, cx);
        }
        window.refresh();
    }

    pub fn is_open(cx: &App) -> bool {
        cx.try_global::<Self>().is_some_and(|l| l.active.is_some())
    }

    /// The dialog on its way out: the same elements without what they do.
    fn leaving(
        view: AnyView,
        page: bool,
        level: f32,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let size = window.viewport_size();
        let visible = crate::phone::visible(window);
        let edge = px(8.);
        let content = div().max_h_full().max_w_full().min_w_0().flex();
        deferred(
            anchored().position(point(px(0.), px(0.))).child(
                div()
                    .id("modal-layer")
                    .occlude()
                    .w(size.width)
                    .h(size.height)
                    .bg(cx.theme().colors.scrim.opacity(level))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(!page, |el| {
                        el.pt(edge + visible.top())
                            .pb(edge + size.height - visible.bottom())
                            .pl(edge + visible.left())
                            .pr(edge + size.width - visible.right())
                    })
                    .child(entering(
                        content.when(page, |el| el.size_full()).child(view),
                        page,
                        level,
                        size.height,
                    )),
            ),
        )
        .with_priority(0)
        .into_any_element()
    }

    /// The scrim and the centred dialog, when one is open.
    pub fn render(window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        cx.try_global::<Self>()?;
        let phone = crate::phone::is_phone(window);
        let now = cx.background_executor().now();
        let still = !phone || cx.reduce_motion();
        let part = |since: Instant, time: Duration| {
            (now.saturating_duration_since(since).as_secs_f32() / time.as_secs_f32()).min(1.)
        };
        let layer = cx.global_mut::<Self>();
        if layer.active.is_none() {
            let leaving = layer.leaving.as_ref()?;
            let left = part(leaving.since, SHEET_LEAVE);
            if still || left >= 1. {
                layer.leaving = None;
                return None;
            }
            window.request_animation_frame();
            let level = 1. - STANDARD.ease(left);
            return Some(Self::leaving(
                leaving.view.clone(),
                leaving.page,
                level,
                window,
                cx,
            ));
        }
        let active = layer.active.as_mut()?;
        let level = match active.shown {
            _ if still => 1.,
            Some(since) => ENTER.ease(part(since, SHEET_ENTER)),
            // The clock starts with the next frame: this one lays the dialog
            // out, which can take a while.
            None => 0.,
        };
        active.shown.get_or_insert(now);
        if level < 1. {
            window.request_animation_frame();
        }
        let view = active.view.clone();
        let focus = active.focus.clone();
        let dismiss_outside = active.dismiss_outside;
        let page = phone && active.page_on_phone;
        // Cover the visible window, not a client-side frame's shadow margin.
        let frame = FrameGeometry::of(window);
        let size = window.viewport_size();
        let width = size.width - frame.inset.left - frame.inset.right;
        let height = size.height - frame.inset.top - frame.inset.bottom;
        // The dialog keeps clear of the notch and the keyboard.
        let visible = crate::phone::visible(window);
        let edge = if phone { px(8.) } else { px(16.) };
        if phone {
            crate::phone::register("modal-as-sheet", ModalLayer::close, window, cx);
        }
        let scrim = cx.theme().colors.scrim;
        let cycle = move |forward: bool, window: &mut Window, cx: &mut App| {
            // Step through the window's tab order until focus is back inside
            // the dialog (bounded, in case it has no tab stops).
            for _ in 0..256 {
                if forward {
                    window.focus_next(cx);
                } else {
                    window.focus_prev(cx);
                }
                if focus.contains_focused(window, cx) {
                    return;
                }
            }
            window.focus(&focus, cx);
        };
        let cycle_back = cycle.clone();
        Some(
            deferred(
                anchored()
                    .position(point(frame.inset.left, frame.inset.top))
                    .child(
                        div()
                            .id("modal-layer")
                            .occlude()
                            .w(width)
                            .h(height)
                            .corners(frame.radius)
                            .bg(scrim.opacity(level))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(!page, |el| {
                                el.pt(edge + visible.top())
                                    .pb(edge + size.height - visible.bottom())
                                    .pl(edge + visible.left())
                                    .pr(edge + size.width - visible.right())
                            })
                            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                if dismiss_outside {
                                    ModalLayer::close(window, cx);
                                }
                            })
                            .child(
                                div()
                                    .key_context(KEY_CONTEXT)
                                    .max_h_full()
                                    // Bounds the shell's own `max_w_full`.
                                    .max_w_full()
                                    .min_w_0()
                                    .flex()
                                    .when(page, |el| el.size_full())
                                    .when(level < 1., |el| entering(el, page, level, height))
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .on_action(|_: &Cancel, window, cx| {
                                        ModalLayer::close(window, cx)
                                    })
                                    .on_action(move |_: &FocusNextInModal, window, cx| {
                                        cycle(true, window, cx)
                                    })
                                    .on_action(move |_: &FocusPreviousInModal, window, cx| {
                                        cycle_back(false, window, cx)
                                    })
                                    .child(view),
                            ),
                    ),
            )
            .with_priority(0)
            .into_any_element(),
        )
    }
}

/// A page comes up from the window's bottom, a dialog fades in.
fn entering(el: gpui::Div, page: bool, level: f32, height: Pixels) -> gpui::Div {
    let el = el.relative();
    if page {
        el.top(height * (1. - level))
    } else {
        el.top(px(24.) * (1. - level)).opacity(level)
    }
}

/// Dialog widths, as in the ui-kit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DialogSize {
    /// Confirmations: 26rem.
    Confirm,
    /// Small forms: 30rem.
    Small,
    #[default]
    Default,
    /// 42rem.
    Medium,
    /// 60rem.
    Wide,
}

impl DialogSize {
    fn width(self) -> gpui::Rems {
        match self {
            DialogSize::Confirm => rems(26.),
            DialogSize::Small => rems(30.),
            DialogSize::Default => rems(47.5),
            DialogSize::Medium => rems(42.),
            DialogSize::Wide => rems(60.),
        }
    }
}

/// The frame of a dialog: title, optional description and a close button
/// in the header, the body, and an optional footer of buttons (right
/// aligned). Put it in the view passed to [`ModalLayer::open`], with the
/// view's focus handle.
#[derive(IntoElement)]
pub struct DialogShell {
    id: ElementId,
    focus: FocusHandle,
    title: SharedString,
    context: Option<SharedString>,
    description: Option<SharedString>,
    /// Before the title (a status glyph).
    leading: Option<AnyElement>,
    /// Inline after the title (a status badge).
    adornment: Option<AnyElement>,
    /// Header buttons before Close.
    actions: Vec<AnyElement>,
    size: DialogSize,
    height: Option<gpui::Rems>,
    scroll: Option<ScrollHandle>,
    close_label: SharedString,
    body: Vec<AnyElement>,
    footer: Vec<AnyElement>,
}

impl DialogShell {
    pub fn new(
        id: impl Into<ElementId>,
        focus: &FocusHandle,
        title: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            focus: focus.clone(),
            title: title.into(),
            context: None,
            description: None,
            leading: None,
            adornment: None,
            actions: Vec::new(),
            size: DialogSize::default(),
            height: None,
            scroll: None,
            close_label: "Close dialog".into(),
            body: Vec::new(),
            footer: Vec::new(),
        }
    }

    /// A few muted words after the title that say what the dialog is about:
    /// a repository, a folder. They truncate.
    pub fn context(mut self, context: impl Into<SharedString>) -> Self {
        self.context = Some(context.into());
        self
    }

    /// A sentence under the title, which wraps.
    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// An element before the title.
    pub fn leading(mut self, element: impl IntoElement) -> Self {
        self.leading = Some(element.into_any_element());
        self
    }

    /// An element inline after the title, such as a status badge.
    pub fn title_adornment(mut self, element: impl IntoElement) -> Self {
        self.adornment = Some(element.into_any_element());
        self
    }

    /// A header button, placed before Close (in reading order).
    pub fn header_action(mut self, element: impl IntoElement) -> Self {
        self.actions.push(element.into_any_element());
        self
    }

    /// The name of the header's close button, when "Close dialog" is too
    /// general.
    pub fn close_label(mut self, label: impl Into<SharedString>) -> Self {
        self.close_label = label.into();
        self
    }

    pub fn size(mut self, size: DialogSize) -> Self {
        self.size = size;
        self
    }

    /// A height that does not follow the content, so the footer stays in
    /// place when the content changes. The window still limits it.
    pub fn height(mut self, height: gpui::Rems) -> Self {
        self.height = Some(height);
        self
    }

    /// Scrolls the body with the caller's handle, for a dialog that replaces
    /// its content, and says "More below" while some is hidden.
    pub fn scroll(mut self, scroll: &ScrollHandle) -> Self {
        self.scroll = Some(scroll.clone());
        self
    }

    /// A footer element (usually buttons, in reading order).
    pub fn footer(mut self, element: impl IntoElement) -> Self {
        self.footer.push(element.into_any_element());
        self
    }
}

impl ParentElement for DialogShell {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.body.extend(elements)
    }
}

impl RenderOnce for DialogShell {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let max_h: Pixels =
            crate::phone::visible(window).size.height - rems(2.).to_pixels(window.rem_size());
        let title = self.title.clone();
        let hints = self.scroll.is_some();
        let body_scroll = self.scroll.unwrap_or_else(|| {
            window
                .use_keyed_state("dialog-scroll", cx, |_, _| ScrollHandle::new())
                .read(cx)
                .clone()
        });
        // A body that scrolls is cut at the footer, so a line says so.
        let scrolls = body_scroll.max_offset().y > px(0.);
        let more = hints && more_below(&body_scroll);
        let content = v_flex_div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(
                div()
                    .h_flex()
                    .flex_none()
                    .min_h(rems(2.25))
                    .gap_2()
                    .pl_3()
                    .pr_1p5()
                    .children(self.leading.map(|el| div().flex_none().child(el)))
                    .child(
                        div()
                            .h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_2()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(title),
                            )
                            .children(self.adornment.map(|el| div().flex_none().child(el)))
                            .when_some(self.context, |el, context| {
                                el.child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_color(c.text.muted)
                                        .child(context),
                                )
                            }),
                    )
                    .child(
                        div()
                            .h_flex()
                            .flex_none()
                            .gap_0p5()
                            .children(self.actions)
                            .child(
                                IconButton::new("dialog-close", IconName::X, self.close_label)
                                    .size(ControlSize::Small)
                                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
                            ),
                    ),
            )
            .when_some(self.description, |el, text| {
                el.child(
                    div()
                        .flex_none()
                        .px_3()
                        .pb_2()
                        .text_color(c.text.muted)
                        .child(text),
                )
            })
            .when(!self.body.is_empty(), |el| {
                el.child(
                    div()
                        .v_flex()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .child(
                            div()
                                .id("dialog-body")
                                .v_flex()
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scroll()
                                .track_scroll(&body_scroll)
                                .gap_2()
                                .px_3()
                                .pt_1()
                                .pb_3()
                                .children(self.body),
                        )
                        .child(Scrollbar::new("dialog-scrollbar", body_scroll.clone()))
                        .when(more, |el| el.child(more_hint(&body_scroll, cx)))
                        // How much is hidden is known only after layout.
                        .when(hints, |el| {
                            el.child(
                                canvas(
                                    move |_, window, _| {
                                        if more_below(&body_scroll) != more {
                                            window.request_animation_frame();
                                        }
                                    },
                                    |_, _, _, _| {},
                                )
                                .absolute(),
                            )
                        }),
                )
            })
            .when(!self.footer.is_empty(), |el| {
                el.child(
                    div()
                        .h_flex()
                        .flex_none()
                        .justify_end()
                        .flex_wrap()
                        .gap_2()
                        .px_3()
                        .pt_2()
                        .pb_3()
                        .when(scrolls, |el| el.border_t_1().border_color(c.border.variant))
                        .children(self.footer),
                )
            });
        div()
            .flex()
            .flex_col()
            .id(self.id)
            .track_focus(&self.focus)
            .role(Role::Dialog)
            .aria_label(self.title)
            .w(self.size.width())
            .max_w_full()
            .max_h(max_h)
            .when_some(self.height, |el, height| el.h(height))
            .elevation(Elevation::Modal, cx)
            .overflow_hidden()
            .text_role(TextRole::Ui)
            .text_color(c.text.default)
            .child(content)
    }
}

/// Whether body content is hidden below the edge.
fn more_below(scroll: &ScrollHandle) -> bool {
    scroll.max_offset().y + scroll.offset().y > px(4.)
}

/// A fade over the body's bottom edge with a button that scrolls on.
fn more_hint(scroll: &ScrollHandle, cx: &App) -> impl IntoElement {
    let surface = cx.theme().colors.surface.elevated;
    let scroll = scroll.clone();
    div()
        .absolute()
        .bottom_0()
        .left_0()
        .right_0()
        .h(rems(2.75))
        .pb_1()
        .flex()
        .items_end()
        .justify_center()
        .bg(linear_gradient(
            0.,
            linear_color_stop(surface, 0.35),
            linear_color_stop(surface.opacity(0.), 1.),
        ))
        // The content below must not get the click too.
        .child(
            div().block_mouse_except_scroll().child(
                Button::new("dialog-more", "More below")
                    .icon(IconName::ChevronDown)
                    .size(ControlSize::Small)
                    .on_click(move |_, window, _| {
                        let page = scroll.bounds().size.height * 0.75;
                        let y = (scroll.offset().y - page).max(-scroll.max_offset().y);
                        scroll.set_offset(point(px(0.), y));
                        window.refresh();
                    }),
            ),
        )
}

fn v_flex_div() -> gpui::Div {
    div().v_flex()
}

/// A confirmation: title, description, Cancel and a confirm button
/// (the destructive style for deletions). Confirm runs `on_confirm`, then closes.
pub struct ConfirmDialog {
    focus: FocusHandle,
    title: SharedString,
    description: Option<SharedString>,
    confirm_label: SharedString,
    destructive: bool,
    on_confirm: CloseHandler,
}

/// What [`ConfirmDialog::open`] shows.
pub struct Confirm {
    pub title: SharedString,
    pub description: Option<SharedString>,
    pub confirm_label: SharedString,
    pub destructive: bool,
}

impl ConfirmDialog {
    pub fn open(
        confirm: Confirm,
        on_confirm: impl Fn(&mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut App,
    ) {
        let view = cx.new(|cx| ConfirmDialog {
            focus: cx.focus_handle(),
            title: confirm.title,
            description: confirm.description,
            confirm_label: confirm.confirm_label,
            destructive: confirm.destructive,
            on_confirm: Rc::new(on_confirm),
        });
        ModalLayer::open(view, ModalOptions::default(), window, cx);
    }
}

impl Focusable for ConfirmDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ConfirmDialog {
    fn render(&mut self, _window: &mut Window, _cx: &mut gpui::Context<Self>) -> impl IntoElement {
        crate::perf_rendered!();
        use crate::components::{Button, ButtonStyle};
        let on_confirm = self.on_confirm.clone();
        DialogShell::new("confirm-dialog", &self.focus, self.title.clone())
            .size(DialogSize::Confirm)
            .when_some(self.description.clone(), |d, text| d.description(text))
            .footer(
                Button::new("confirm-cancel", "Cancel")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                Button::new("confirm-ok", self.confirm_label.clone())
                    .style(if self.destructive {
                        ButtonStyle::Destructive
                    } else {
                        ButtonStyle::Solid
                    })
                    .on_click(move |_, window, cx| {
                        on_confirm(window, cx);
                        ModalLayer::close(window, cx);
                    }),
            )
    }
}
