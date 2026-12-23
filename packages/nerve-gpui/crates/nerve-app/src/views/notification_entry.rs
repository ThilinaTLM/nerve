//! The one notification entry of the bell's list (the web's
//! `NotificationEntry.svelte`): an outlined card with an icon tile and status
//! badge, title · time, one muted line, progress, actions and an optional
//! disclosed body. Settled entries fold to one line.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ElementId, FontWeight, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, px, relative, rems,
};
use nerve_ui::components::Tooltip;
use nerve_ui::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryTone {
    Attention,
    Failed,
    /// Worth fixing, but nothing failed for the user's work.
    Warning,
    Info,
    Running,
    Succeeded,
    Cancelled,
}

impl EntryTone {
    fn status_icon(self) -> Option<(IconName, TextColor)> {
        match self {
            EntryTone::Attention => Some((IconName::BellRing, Tone::Warning.into())),
            EntryTone::Failed => Some((IconName::CircleAlert, Tone::Destructive.into())),
            EntryTone::Warning => Some((IconName::TriangleAlert, Tone::Warning.into())),
            EntryTone::Info => Some((IconName::Info, Tone::Info.into())),
            EntryTone::Running => None,
            EntryTone::Succeeded => Some((IconName::CircleCheck, Tone::Success.into())),
            EntryTone::Cancelled => Some((IconName::Ban, TextColor::Muted)),
        }
    }
}

type Handler = Rc<dyn Fn(&mut Window, &mut App)>;

/// A button under an entry; the first is outlined unless it destroys.
pub struct EntryAction {
    label: SharedString,
    run: Handler,
    destructive: bool,
    disabled: bool,
}

impl EntryAction {
    pub fn new(
        label: impl Into<SharedString>,
        run: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            run: Rc::new(run),
            destructive: false,
            disabled: false,
        }
    }

    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

#[derive(IntoElement)]
pub struct NotificationEntry {
    id: SharedString,
    tone: EntryTone,
    icon: Option<IconName>,
    title: SharedString,
    /// A tooltip for the title, such as a file's full path.
    title_hint: Option<SharedString>,
    context: SharedString,
    detail: Option<SharedString>,
    time: Option<SharedString>,
    unread: bool,
    progress: Option<f32>,
    actions: Vec<EntryAction>,
    /// The toggle that reveals the body: (label, expanded, toggle).
    disclosure: Option<(SharedString, bool, Handler)>,
    body: Option<AnyElement>,
    highlighted: bool,
    compact: bool,
    open: Option<Handler>,
    dismiss: Option<Handler>,
}

impl NotificationEntry {
    pub fn new(
        id: impl Into<SharedString>,
        tone: EntryTone,
        title: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            tone,
            icon: None,
            title: title.into(),
            title_hint: None,
            context: SharedString::default(),
            detail: None,
            time: None,
            unread: false,
            progress: None,
            actions: Vec::new(),
            disclosure: None,
            body: None,
            highlighted: false,
            compact: false,
            open: None,
            dismiss: None,
        }
    }

    /// What the entry is about; the tone becomes a badge on it. Without it
    /// the tile shows the tone's icon.
    pub fn icon(mut self, icon: Option<IconName>) -> Self {
        self.icon = icon;
        self
    }

    pub fn title_hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.title_hint = Some(hint.into());
        self
    }

    pub fn context(mut self, context: impl Into<SharedString>) -> Self {
        self.context = context.into();
        self
    }

    pub fn detail(mut self, detail: Option<String>) -> Self {
        self.detail = detail.filter(|d| !d.is_empty()).map(Into::into);
        self
    }

    pub fn time(mut self, time: impl Into<SharedString>) -> Self {
        self.time = Some(time.into());
        self
    }

    pub fn unread(mut self, unread: bool) -> Self {
        self.unread = unread;
        self
    }

    /// The finished share while work runs, 0 to 1.
    pub fn progress(mut self, progress: Option<f32>) -> Self {
        self.progress = progress;
        self
    }

    pub fn action(mut self, action: EntryAction) -> Self {
        self.actions.push(action);
        self
    }

    /// A body revealed by a toggle labelled `label`, e.g. "3 steps".
    pub fn disclosure(
        mut self,
        label: impl Into<SharedString>,
        expanded: bool,
        toggle: impl Fn(&mut Window, &mut App) + 'static,
        body: impl IntoElement,
    ) -> Self {
        self.disclosure = Some((label.into(), expanded, Rc::new(toggle)));
        if expanded {
            self.body = Some(body.into_any_element());
        }
        self
    }

    /// A warning card for what blocks work until the user answers.
    pub fn highlighted(mut self, highlighted: bool) -> Self {
        self.highlighted = highlighted;
        self
    }

    /// One line: title · context · time.
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    /// The whole card leads somewhere.
    pub fn on_open(mut self, open: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.open = Some(Rc::new(open));
        self
    }

    pub fn on_dismiss(mut self, dismiss: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.dismiss = Some(Rc::new(dismiss));
        self
    }
}

impl RenderOnce for NotificationEntry {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let warning = cx.theme().status(Tone::Warning);
        let destructive = cx.theme().status(Tone::Destructive);
        let success = cx.theme().status(Tone::Success);
        let compact = self.compact;
        let (tile_bg, tile_fg): (gpui::Hsla, TextColor) = if self.highlighted {
            (c.surface.elevated, Tone::Warning.into())
        } else {
            match self.tone {
                EntryTone::Attention => (warning.background, Tone::Warning.into()),
                EntryTone::Failed => (destructive.background, Tone::Destructive.into()),
                EntryTone::Warning => (warning.background, Tone::Warning.into()),
                EntryTone::Info => {
                    let info = cx.theme().status(Tone::Info);
                    (info.background, Tone::Info.into())
                }
                EntryTone::Running => (c.element.background, TextColor::Default),
                EntryTone::Succeeded if self.icon.is_none() => {
                    (success.background, Tone::Success.into())
                }
                EntryTone::Succeeded | EntryTone::Cancelled => {
                    (c.element.background, TextColor::Muted)
                }
            }
        };
        let icon_size = if compact {
            IconSize::Small
        } else {
            IconSize::Medium
        };
        let status = self.tone.status_icon();
        let glyph = match (self.icon, status) {
            (Some(icon), _) => Icon::new(icon)
                .size(icon_size)
                .color(tile_fg)
                .into_any_element(),
            (None, Some((icon, color))) => Icon::new(icon)
                .size(icon_size)
                .color(color)
                .into_any_element(),
            (None, None) => Spinner::new().size(icon_size).into_any_element(),
        };
        // A tinted attention tile already says it; other tones get a badge.
        let badge = (self.icon.is_some() && self.tone != EntryTone::Attention).then(|| {
            div()
                .absolute()
                .right(rems(-0.25))
                .bottom(rems(-0.25))
                .size(rems(0.875))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(c.surface.elevated)
                .child(match status {
                    Some((icon, color)) => Icon::new(icon)
                        .size(IconSize::XSmall)
                        .color(color)
                        .into_any_element(),
                    None => Spinner::new().size(IconSize::XSmall).into_any_element(),
                })
        });
        let unread = self.unread.then(|| {
            div()
                .id(SharedString::from(format!("{}-unread", self.id)))
                .role(Role::Image)
                .aria_label("Unread")
                .absolute()
                .top(rems(-0.125))
                .left(rems(-0.125))
                .size(rems(0.5))
                .rounded_full()
                .border_1()
                .border_color(c.surface.elevated)
                .bg(cx.theme().status(Tone::Info).fg)
        });
        let tile = div()
            .relative()
            .flex_none()
            .size(rems(if compact { 1.5 } else { 1.75 }))
            .flex()
            .items_center()
            .justify_center()
            .rounded(nerve_ui::style::radius::MD)
            .bg(tile_bg)
            .child(glyph)
            .children(badge)
            .children(unread);

        let line = [self.context.as_ref(), self.detail.as_deref().unwrap_or("")]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let title = div()
            .flex_1()
            .min_w_0()
            .flex()
            .gap_1()
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .when(self.unread, |el| el.font_weight(FontWeight::MEDIUM))
                    .when(self.tone == EntryTone::Cancelled, |el| {
                        el.text_color(c.text.muted)
                    })
                    .child(self.title.clone())
                    .id(SharedString::from(format!("{}-title", self.id)))
                    .when_some(self.title_hint.clone(), |el, hint| {
                        el.tooltip(Tooltip::text(hint))
                    }),
            )
            .when(compact && !self.context.is_empty(), |el| {
                el.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(c.text.muted)
                        .child(format!("· {}", self.context)),
                )
            });
        let head = h_flex().min_h(rems(1.25)).gap_2().child(title).when_some(
            self.time.clone(),
            |el, time| {
                el.child(
                    div()
                        .flex_none()
                        .text_role(TextRole::Caption)
                        .text_color(c.text.muted)
                        .child(time),
                )
            },
        );

        let buttons = (!self.actions.is_empty() || self.disclosure.is_some()).then(|| {
            let id = self.id.clone();
            h_flex()
                .mt_1()
                .flex_wrap()
                .gap_1()
                .children(self.actions.into_iter().enumerate().map(|(ix, action)| {
                    let run = action.run;
                    Button::new(
                        SharedString::from(format!("{id}-action-{ix}")),
                        action.label,
                    )
                    .size(ControlSize::Small)
                    .disabled(action.disabled)
                    .style(if action.destructive {
                        ButtonStyle::Destructive
                    } else if ix == 0 {
                        ButtonStyle::Outlined
                    } else {
                        ButtonStyle::Ghost
                    })
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        run(window, cx)
                    })
                }))
                .when_some(self.disclosure, |el, (label, expanded, toggle)| {
                    let verb = if expanded { "Hide" } else { "Show" };
                    el.child(
                        ButtonLike::new(
                            SharedString::from(format!("{id}-disclosure")),
                            SharedString::from(format!("{verb} {label}")),
                        )
                        .size(ControlSize::Small)
                        .expanded(expanded)
                        .child(Disclosure::new(expanded))
                        .child(div().text_color(c.text.muted).child(label))
                        .on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            toggle(window, cx)
                        }),
                    )
                })
        });

        let group = SharedString::from(format!("{}-group", self.id));
        let dismiss = self.dismiss.map(|dismiss| {
            // Floats on the corner, so the time never moves.
            div()
                .absolute()
                .top(rems(-0.375))
                .right(rems(-0.375))
                .child(
                    IconButton::new(
                        SharedString::from(format!("{}-dismiss", self.id)),
                        IconName::X,
                        SharedString::from(format!("Dismiss {}", self.title)),
                    )
                    .style(ButtonStyle::Filled)
                    .size(ControlSize::Compact)
                    .visible_on_hover(group.clone())
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        dismiss(window, cx)
                    }),
                )
        });
        let interactive = self.open.is_some();
        let highlighted = self.highlighted;
        let hover = c.ghost.hover;
        let label = if compact || line.is_empty() {
            self.title.clone()
        } else {
            SharedString::from(format!("{}, {line}", self.title))
        };
        h_flex()
            .id(ElementId::Name(self.id.clone()))
            .group(group)
            .role(Role::ListItem)
            .aria_label(label)
            .relative()
            .w_full()
            .gap_2p5()
            .px_2()
            .map(|el| {
                if compact {
                    el.items_center().py_1p5()
                } else {
                    el.items_start().py_2()
                }
            })
            .rounded(nerve_ui::style::radius::LG)
            .border_1()
            .map(|el| {
                if highlighted {
                    el.border_color(warning.border).bg(warning.background)
                } else {
                    el.border_color(c.border.variant)
                }
            })
            .when_some(self.open, |el, open| {
                el.tab_index(0)
                    .cursor_pointer()
                    .focus_visible(|s| s.border_color(c.border.focused))
                    .on_click(move |_, window, cx| open(window, cx))
            })
            .when(interactive && !highlighted, |el| {
                el.hover(move |s| s.bg(hover))
            })
            .child(tile)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(head)
                    .when(!compact && !line.is_empty(), |el| {
                        el.child(
                            div()
                                .id(SharedString::from(format!("{}-line", self.id)))
                                .w_full()
                                .min_w_0()
                                .text_color(c.text.muted)
                                .text_ellipsis()
                                .line_clamp(2)
                                .tooltip(Tooltip::text(line.clone()))
                                .child(line),
                        )
                    })
                    .when_some(self.progress, |el, progress| {
                        el.child(
                            div()
                                .mt_1()
                                .h(px(3.))
                                .w_full()
                                .rounded_full()
                                .bg(c.element.hover)
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(progress.clamp(0., 1.)))
                                        .rounded_full()
                                        .bg(c.solid.accent),
                                ),
                        )
                    })
                    .children(buttons)
                    .children(self.body),
            )
            .children(dismiss)
    }
}
