//! Modal dialogs: one window-level layer ([`ModalLayer`]) that any view can
//! open, and [`DialogShell`], the frame every dialog uses (the ui-kit's
//! `dialog-shell`: header with title, description and close; body; footer).
//!
//! The layer dims the window, blocks the mouse below it, keeps Tab inside
//! the dialog, closes on Escape (and, unless turned off, on a click outside)
//! and gives focus back to where it was when it closes.

use std::rc::Rc;

use gpui::{
    AnyElement, AnyView, App, AppContext, ElementId, Entity, FocusHandle, Focusable, FontWeight,
    Global, InteractiveElement, IntoElement, KeyBinding, MouseButton, ParentElement, Pixels,
    Render, RenderOnce, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    Window, actions, anchored, deferred, div, point, prelude::FluentBuilder, px, rems,
};

use crate::components::{IconButton, Scrollbar};
use crate::icon::IconName;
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
}

/// The open dialog, if any. Render [`ModalLayer::render`] once at the root
/// of each window.
#[derive(Default)]
pub struct ModalLayer {
    active: Option<Active>,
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
        cx.default_global::<Self>().active = Some(Active {
            view: view.into(),
            focus: focus.clone(),
            restore,
            dismiss_outside: !options.keep_on_outside_click,
            page_on_phone: false,
            on_close: options.on_close,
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

    /// The scrim and the centred dialog, when one is open.
    pub fn render(window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let layer = cx.try_global::<Self>()?;
        let active = layer.active.as_ref()?;
        let view = active.view.clone();
        let focus = active.focus.clone();
        let dismiss_outside = active.dismiss_outside;
        // Cover the visible window, not a client-side frame's shadow margin.
        let frame = FrameGeometry::of(window);
        let size = window.viewport_size();
        let width = size.width - frame.inset.left - frame.inset.right;
        let height = size.height - frame.inset.top - frame.inset.bottom;
        // The dialog keeps clear of the notch and the keyboard.
        let visible = crate::phone::visible(window);
        let phone = crate::phone::is_phone(window);
        let page = phone && active.page_on_phone;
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
                            .bg(scrim)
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

/// Dialog widths, as in the ui-kit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DialogSize {
    /// Confirmations: 26rem, no header or footer hairlines.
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
    description: Option<SharedString>,
    /// Before the title block (a status glyph).
    leading: Option<AnyElement>,
    /// Inline after the title (a status badge).
    adornment: Option<AnyElement>,
    /// Header buttons before Close.
    actions: Vec<AnyElement>,
    size: DialogSize,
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
            description: None,
            leading: None,
            adornment: None,
            actions: Vec::new(),
            size: DialogSize::default(),
            close_label: "Close dialog".into(),
            body: Vec::new(),
            footer: Vec::new(),
        }
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// An element before the title block, centred on the title line.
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
        let confirm = self.size == DialogSize::Confirm;
        let hairline = c.border.default.opacity(0.6);
        let max_h: Pixels =
            crate::phone::visible(window).size.height - rems(2.).to_pixels(window.rem_size());
        let title = self.title.clone();
        let body_scroll = window
            .use_keyed_state("dialog-scroll", cx, |_, _| ScrollHandle::new())
            .read(cx)
            .clone();
        v_flex_div()
            .id(self.id)
            .track_focus(&self.focus)
            .role(Role::Dialog)
            .aria_label(title.clone())
            .w(self.size.width())
            .max_w_full()
            .max_h(max_h)
            .elevation(Elevation::Modal, cx)
            .bg(c.surface.card)
            .overflow_hidden()
            .child(
                div()
                    .h_flex()
                    .items_start()
                    .gap_2()
                    .when(confirm, |el| el.px_3().pt_3().pb_1())
                    .when(!confirm, |el| {
                        el.px_3().py_2().border_b_1().border_color(hairline)
                    })
                    .when_some(self.leading, |el, leading| {
                        el.child(
                            div()
                                .flex_none()
                                .h(TextRole::Heading.line_height())
                                .flex()
                                .items_center()
                                .child(leading),
                        )
                    })
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_2()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .min_w_0()
                                            .text_role(TextRole::Heading)
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(c.text.default)
                                            .child(title),
                                    )
                                    .children(self.adornment),
                            )
                            .when_some(self.description, |el, d| {
                                el.child(
                                    div()
                                        .text_role(TextRole::Ui)
                                        .text_color(c.text.muted)
                                        .child(d),
                                )
                            }),
                    )
                    .children(self.actions)
                    .child(
                        IconButton::new("dialog-close", IconName::X, self.close_label)
                            .size(ControlSize::Small)
                            .on_click(|_, window, cx| ModalLayer::close(window, cx)),
                    ),
            )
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
                                .gap_3()
                                // The header's and footer's padding, so the
                                // body lines up with the title.
                                .px_3()
                                .py_3()
                                .when(confirm, |el| el.pt_0().pb_1())
                                .text_role(TextRole::Ui)
                                .text_color(c.text.default)
                                .children(self.body),
                        )
                        .child(Scrollbar::new("dialog-scrollbar", body_scroll.clone())),
                )
            })
            .when(!self.footer.is_empty(), |el| {
                el.child(
                    div()
                        .h_flex()
                        .justify_end()
                        .flex_wrap()
                        .gap_2()
                        .px_3()
                        .when(confirm, |el| el.pt_2().pb_3())
                        .when(!confirm, |el| el.py_2().border_t_1().border_color(hairline))
                        .children(self.footer),
                )
            })
    }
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
