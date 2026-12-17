use std::rc::Rc;

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, rems,
};

use crate::components::{ButtonLike, ButtonStyle};
use crate::icon::{Icon, IconName};
use crate::label::{Label, TextColor};
use crate::style::{ControlSize, Elevation, IconSize, StyledExt, TextRole};

type MenuHandler = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

pub enum MenuEntry {
    Item {
        label: SharedString,
        icon: Option<IconName>,
        disabled: bool,
        destructive: bool,
        handler: MenuHandler,
    },
    Header(SharedString),
    Separator,
}

impl MenuEntry {
    pub fn item(
        label: impl Into<SharedString>,
        handler: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        MenuEntry::Item {
            label: label.into(),
            icon: None,
            disabled: false,
            destructive: false,
            handler: Rc::new(handler),
        }
    }

    pub fn icon(mut self, name: IconName) -> Self {
        if let MenuEntry::Item { icon, .. } = &mut self {
            *icon = Some(name);
        }
        self
    }

    pub fn disabled(mut self, value: bool) -> Self {
        if let MenuEntry::Item { disabled, .. } = &mut self {
            *disabled = value;
        }
        self
    }

    pub fn destructive(mut self) -> Self {
        if let MenuEntry::Item { destructive, .. } = &mut self {
            *destructive = true;
        }
        self
    }
}

/// The body of a context menu or dropdown: an elevated list of items,
/// headers and separators. The owner positions it (`anchored`) and decides
/// when it closes; `on_dismiss` runs after any item is chosen.
#[derive(IntoElement)]
pub struct ContextMenu {
    id: SharedString,
    entries: Vec<MenuEntry>,
    on_dismiss: Option<MenuHandler>,
}

impl ContextMenu {
    pub fn new(id: impl Into<SharedString>, entries: Vec<MenuEntry>) -> Self {
        Self {
            id: id.into(),
            entries,
            on_dismiss: None,
        }
    }

    pub fn on_dismiss(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for ContextMenu {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let dismiss = self.on_dismiss;
        let rows: Vec<AnyElement> = self
            .entries
            .into_iter()
            .enumerate()
            .map(|(ix, entry)| match entry {
                MenuEntry::Separator => div()
                    .my_1()
                    .mx_neg_1()
                    .h(gpui::px(1.))
                    .bg(gpui::transparent_black())
                    .border_t_1()
                    .border_color(crate::ActiveTheme::theme(cx).colors.border.variant)
                    .into_any_element(),
                MenuEntry::Header(label) => div()
                    .px_2()
                    .pt_1()
                    .pb_0p5()
                    .child(
                        Label::new(label)
                            .role(TextRole::Caption)
                            .color(TextColor::Muted),
                    )
                    .into_any_element(),
                MenuEntry::Item {
                    label,
                    icon,
                    disabled,
                    destructive,
                    handler,
                } => {
                    let dismiss = dismiss.clone();
                    let color = if disabled {
                        TextColor::Disabled
                    } else if destructive {
                        TextColor::Status(crate::Tone::Destructive)
                    } else {
                        TextColor::Default
                    };
                    ButtonLike::new(
                        SharedString::from(format!("{}-{ix}", self.id)),
                        label.clone(),
                    )
                    .role(Role::MenuItem)
                    .size(ControlSize::Medium)
                    .when(destructive, |b| b.style(ButtonStyle::GhostDestructive))
                    .full_width()
                    .disabled(disabled)
                    .on_click(move |_, window, cx| {
                        handler(window, cx);
                        if let Some(dismiss) = &dismiss {
                            dismiss(window, cx);
                        }
                    })
                    .child(
                        div()
                            .h_flex()
                            .gap_2()
                            .when_some(icon, |el, icon| {
                                el.child(Icon::new(icon).size(IconSize::Small).color(
                                    if destructive || disabled {
                                        color
                                    } else {
                                        TextColor::Muted
                                    },
                                ))
                            })
                            .child(Label::new(label).color(color)),
                    )
                    .into_any_element()
                }
            })
            .collect();
        div()
            .id(self.id)
            .role(Role::Menu)
            .elevation(Elevation::Elevated, cx)
            .min_w(rems(13.))
            .p_1()
            .v_flex()
            .occlude()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(rows)
    }
}
