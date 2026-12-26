//! `PageList` and `PageItem`: the one anatomy of an entity list (the web's
//! `PageList` and `PageItem`). A row is an icon, a title with badges for
//! exceptional states and one status line (a problem replaces it); then
//! meta, icon actions, the switch and a chevron. The whole row opens the
//! item.

use std::rc::Rc;

use gpui::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, rems,
};

use crate::components::{Badge, Switch, Tooltip};
use crate::icon::{Icon, IconName};
use crate::label::TextColor;
use crate::style::{IconSize, StyledExt, TextRole, h_flex, radius, v_flex};
use crate::theme::{ActiveTheme, Tone};

type Handler = Rc<dyn Fn(&mut Window, &mut App)>;

/// A card of hairline-separated [`PageItem`]s.
#[derive(IntoElement)]
pub struct PageList {
    id: ElementId,
    label: SharedString,
    rows: Vec<AnyElement>,
}

impl PageList {
    /// `label` is the list's accessible name.
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            rows: Vec::new(),
        }
    }

    pub fn row(mut self, row: impl IntoElement) -> Self {
        self.rows.push(row.into_any_element());
        self
    }

    pub fn rows(mut self, rows: impl IntoIterator<Item = impl IntoElement>) -> Self {
        self.rows
            .extend(rows.into_iter().map(IntoElement::into_any_element));
        self
    }
}

impl RenderOnce for PageList {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let border = c.border.variant;
        v_flex()
            .id(self.id)
            .role(Role::List)
            .aria_label(self.label)
            .w_full()
            .overflow_hidden()
            .rounded(radius::LG)
            .border_1()
            .border_color(c.border.default)
            .bg(c.surface.card)
            .children(self.rows.into_iter().enumerate().map(move |(ix, row)| {
                div()
                    .w_full()
                    .when(ix > 0, |el| el.border_t_1().border_color(border))
                    .child(row)
            }))
    }
}

/// The leading slot of a row.
enum Leading {
    None,
    Icon(IconName, Option<SharedString>),
    /// A custom mark, or a radio in a list that chooses one of its items.
    Element(AnyElement),
}

#[derive(IntoElement)]
pub struct PageItem {
    id: SharedString,
    title: SharedString,
    leading: Leading,
    muted: bool,
    summary: Option<SharedString>,
    mono: bool,
    compact: bool,
    problem: Option<SharedString>,
    problem_action: Option<(SharedString, Handler)>,
    badges: Vec<AnyElement>,
    meta: Vec<AnyElement>,
    actions: Vec<AnyElement>,
    switch: Option<Switch>,
    always: bool,
    below: Option<AnyElement>,
    on_open: Option<(SharedString, Handler)>,
    chevron: bool,
}

impl PageItem {
    /// `id` is unique in its list; it prefixes the ids of the row's controls.
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            leading: Leading::None,
            muted: false,
            summary: None,
            mono: false,
            compact: false,
            problem: None,
            problem_action: None,
            badges: Vec::new(),
            meta: Vec::new(),
            actions: Vec::new(),
            switch: None,
            always: false,
            below: None,
            on_open: None,
            chevron: true,
        }
    }

    /// The identity icon in a tile.
    pub fn icon(mut self, icon: IconName) -> Self {
        self.leading = Leading::Icon(icon, None);
        self
    }

    /// The icon tile with a tooltip naming its kind.
    pub fn labelled_icon(mut self, icon: IconName, label: impl Into<SharedString>) -> Self {
        self.leading = Leading::Icon(icon, Some(label.into()));
        self
    }

    /// A custom mark, or a radio, in the icon's slot.
    pub fn leading(mut self, element: impl IntoElement) -> Self {
        self.leading = Leading::Element(element.into_any_element());
        self
    }

    /// Muted title and icon: the item is off.
    pub fn muted(mut self, muted: bool) -> Self {
        self.muted = muted;
        self
    }

    /// The status line.
    pub fn summary(mut self, text: impl Into<SharedString>) -> Self {
        self.summary = Some(text.into());
        self
    }

    /// The summary is a path or command.
    pub fn mono(mut self, mono: bool) -> Self {
        self.mono = mono;
        self
    }

    /// A row that is only its title, which wraps when it is long.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// Replaces the summary in warning tone.
    pub fn problem(mut self, text: impl Into<SharedString>) -> Self {
        self.problem = Some(text.into());
        self
    }

    /// The problem line's fix.
    pub fn problem_action(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.problem_action = Some((label.into(), Rc::new(handler)));
        self
    }

    /// An exceptional state beside the title.
    pub fn badge(mut self, badge: impl IntoElement) -> Self {
        self.badges.push(badge.into_any_element());
        self
    }

    /// Quiet trailing content before the switch.
    pub fn meta(mut self, meta: impl IntoElement) -> Self {
        self.meta.push(meta.into_any_element());
        self
    }

    /// An icon action other than opening.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// The row's own switch (not the layered pair, which is [`Self::meta`]).
    pub fn switch(mut self, switch: Switch) -> Self {
        self.switch = Some(switch);
        self
    }

    /// "Always on" in place of the switch.
    pub fn always_on(mut self) -> Self {
        self.always = true;
        self
    }

    /// Content under the status line.
    pub fn below(mut self, element: impl IntoElement) -> Self {
        self.below = Some(element.into_any_element());
        self
    }

    /// Opens the item from anywhere on the row; `label` names that action.
    pub fn on_open(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_open = Some((label.into(), Rc::new(handler)));
        self
    }

    /// No chevron slot: a list whose rows never open anything.
    pub fn no_chevron(mut self) -> Self {
        self.chevron = false;
        self
    }
}

impl RenderOnce for PageItem {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let warning = cx.theme().status(Tone::Warning).fg;
        let id = self.id;
        let name = |part: &str| SharedString::from(format!("{id}-{part}"));
        let title_color = if self.muted {
            c.text.muted
        } else {
            c.text.default
        };
        let leading = match self.leading {
            Leading::None => None,
            Leading::Icon(icon, label) => Some(
                div()
                    .id(name("icon"))
                    .size(rems(2.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(radius::MD)
                    .border_1()
                    .border_color(c.border.default)
                    .bg(c.surface.card)
                    .child(Icon::new(icon).size(IconSize::Medium).color(if self.muted {
                        TextColor::Muted
                    } else {
                        TextColor::Default
                    }))
                    .when_some(label, |el, label| {
                        el.role(Role::Image)
                            .aria_label(label.clone())
                            .tooltip(Tooltip::text(label))
                    })
                    .into_any_element(),
            ),
            Leading::Element(element) => Some(element),
        };
        let problem = self.problem.filter(|_| !self.compact && !self.muted);
        let action = self.problem_action;
        let status = match problem {
            Some(problem) => Some(
                h_flex()
                    .min_w_0()
                    .gap_1()
                    .text_role(TextRole::Caption)
                    .text_color(warning)
                    .child(
                        Icon::new(IconName::TriangleAlert)
                            .size(IconSize::XSmall)
                            .color(TextColor::from(Tone::Warning)),
                    )
                    // A cut-off line is read in full on hover.
                    .child(
                        div()
                            .id(name("problem"))
                            .min_w_0()
                            .truncate()
                            .tooltip(Tooltip::text(problem.clone()))
                            .child(problem),
                    )
                    .when_some(action, |el, (label, handler)| {
                        let accessible = SharedString::from(format!("{label} {}", self.title));
                        el.child(div().flex_none().text_color(c.text.muted).child("·"))
                            .child(
                                div()
                                    .id(name("fix"))
                                    .role(Role::Button)
                                    .aria_label(accessible)
                                    .tab_index(0)
                                    .flex_none()
                                    .cursor_pointer()
                                    .rounded(radius::SM)
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .hover(|s| s.text_color(c.text.default))
                                    .focus_visible(|s| s.bg(c.ghost.hover))
                                    .child(label)
                                    .on_click(move |_, window, cx| {
                                        // The row under it opens the item.
                                        cx.stop_propagation();
                                        handler(window, cx)
                                    }),
                            )
                    })
                    .into_any_element(),
            ),
            None => self.summary.filter(|_| !self.compact).map(|summary| {
                div()
                    .id(name("summary"))
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::Caption)
                    .text_color(c.text.muted)
                    .when(self.mono, |el| el.font_mono())
                    .tooltip(Tooltip::text(summary.clone()))
                    .child(summary)
                    .into_any_element()
            }),
        };
        let text = v_flex()
            .flex_1()
            .min_w_0()
            .gap_0p5()
            .child(
                h_flex()
                    .min_w_0()
                    .gap_1p5()
                    .child(
                        div()
                            .min_w_0()
                            // A compact row is only its title, such as what an
                            // extension may reach, so it is never cut off.
                            .when(!self.compact, |el| el.truncate())
                            .text_color(title_color)
                            .child(self.title.clone()),
                    )
                    .children(self.badges),
            )
            .children(status)
            .children(self.below);
        let open = self.on_open;
        let switch = self.switch.map(Switch::hide_label);
        let trailing = !self.meta.is_empty() || !self.actions.is_empty() || switch.is_some();
        let chevron = self.chevron && (open.is_some() || self.actions.is_empty());
        let row = h_flex()
            .id(name("row"))
            .w_full()
            .min_w_0()
            .gap_3()
            .px_3()
            .map(|el| {
                if self.compact {
                    el.min_h(rems(2.5)).py_1()
                } else {
                    el.min_h(rems(3.5)).py_2()
                }
            })
            .text_role(TextRole::Ui)
            .children(leading.map(|el| {
                div()
                    .flex_none()
                    .size(rems(2.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(el)
            }))
            .child(text)
            .when(trailing || self.always, |el| {
                el.child(
                    h_flex()
                        .flex_none()
                        .gap_2()
                        // A click on a control does not open the item.
                        .child(
                            h_flex()
                                .id(name("controls"))
                                .gap_2()
                                .on_click(|_, _, cx| cx.stop_propagation())
                                .children(self.meta)
                                .children(self.actions)
                                .children(switch),
                        )
                        .when(self.always, |el| {
                            el.child(
                                div()
                                    .text_role(TextRole::Caption)
                                    .text_color(c.text.muted)
                                    .child("Always on"),
                            )
                        }),
                )
            })
            .when(chevron, |el| {
                el.child(div().flex_none().w(rems(1.)).when(open.is_some(), |el| {
                    el.child(
                        Icon::new(IconName::ChevronRight)
                            .size(IconSize::Small)
                            .color(TextColor::Muted),
                    )
                }))
            });
        match open {
            Some((label, handler)) => row
                .role(Role::Button)
                .aria_label(label)
                .tab_index(0)
                .cursor_pointer()
                .hover(|s| s.bg(c.ghost.hover))
                .focus_visible(|s| s.bg(c.ghost.hover))
                .on_click(move |_: &ClickEvent, window, cx| handler(window, cx))
                .into_any_element(),
            None => row
                .role(Role::ListItem)
                .aria_label(self.title)
                .into_any_element(),
        }
    }
}

/// A badge that explains itself on hover.
#[derive(IntoElement)]
pub struct TipBadge {
    id: ElementId,
    text: SharedString,
    tip: SharedString,
    tone: Tone,
}

impl TipBadge {
    pub fn new(
        id: impl Into<ElementId>,
        text: impl Into<SharedString>,
        tip: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            tip: tip.into(),
            tone: Tone::Neutral,
        }
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }
}

impl RenderOnce for TipBadge {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div()
            .id(self.id)
            .flex_none()
            .child(Badge::new(self.text).tone(self.tone))
            .tooltip(Tooltip::text(self.tip))
    }
}
