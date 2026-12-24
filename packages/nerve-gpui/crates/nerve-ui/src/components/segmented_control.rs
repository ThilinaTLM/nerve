use std::rc::Rc;

use gpui::{
    App, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};

use crate::components::{ButtonLike, ButtonStyle, Tooltip};
use crate::icon::{Icon, IconName};
use crate::label::{Label, TextColor};
use crate::style::{ControlSize, IconSize, StyledExt, radius};
use crate::theme::ActiveTheme;

type SelectHandler = Rc<dyn Fn(&SharedString, &mut Window, &mut App) + 'static>;

/// One option of a [`SegmentedControl`].
#[derive(Clone, Debug)]
pub struct SegmentOption {
    pub id: SharedString,
    pub label: SharedString,
    pub icon: Option<IconName>,
    pub count: Option<SharedString>,
    pub disabled: bool,
}

impl SegmentOption {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            count: None,
            disabled: false,
        }
    }

    /// Shows the icon alone; the label becomes the tooltip and the
    /// accessible name.
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Muted text after the label or icon: a count or a size.
    pub fn count(mut self, count: impl Into<SharedString>) -> Self {
        self.count = Some(count.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// A compact row of mutually exclusive options (e.g. the thinking level).
/// A radio group for assistive technology; each segment is a [`ButtonLike`].
#[derive(IntoElement)]
pub struct SegmentedControl {
    id: SharedString,
    name: SharedString,
    options: Vec<SegmentOption>,
    selected: Option<SharedString>,
    size: ControlSize,
    chips: bool,
    full_width: bool,
    on_select: Option<SelectHandler>,
}

impl SegmentedControl {
    /// `name` is the group's accessible name (e.g. "Thinking level").
    pub fn new(id: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            options: Vec::new(),
            selected: None,
            size: ControlSize::Compact,
            chips: false,
            full_width: false,
            on_select: None,
        }
    }

    pub fn option(mut self, option: SegmentOption) -> Self {
        self.options.push(option);
        self
    }

    pub fn options(mut self, options: impl IntoIterator<Item = SegmentOption>) -> Self {
        self.options.extend(options);
        self
    }

    pub fn selected(mut self, id: Option<impl Into<SharedString>>) -> Self {
        self.selected = id.map(Into::into);
        self
    }

    /// Loose chips without a track: the selected one is tinted and keeps
    /// the default text colour (the model picker's reasoning levels).
    pub fn chips(mut self) -> Self {
        self.chips = true;
        self
    }

    /// The size of a segment, `Compact` by default. `Medium` segments make a
    /// track as high as a field.
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// Fills the width with equal segments: the parts of a phone's page.
    pub fn full_width(mut self) -> Self {
        self.full_width = true;
        self
    }

    /// Called with the chosen option's id; not called for the selected one.
    pub fn on_select(
        mut self,
        handler: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for SegmentedControl {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let track = cx.theme().colors.surface.field;
        let segments = self.options.into_iter().map(|option| {
            let selected = self.selected.as_ref() == Some(&option.id);
            let color = if option.disabled {
                TextColor::Disabled
            } else if selected {
                TextColor::Default
            } else {
                TextColor::Muted
            };
            let mut button = ButtonLike::new(
                SharedString::from(format!("{}-{}", self.id, option.id)),
                match &option.count {
                    Some(count) => SharedString::from(format!("{}, {count}", option.label)),
                    None => option.label.clone(),
                },
            )
            .role(Role::RadioButton)
            .size(self.size)
            .selected(selected && self.chips)
            .when(selected && !self.chips, |el| el.style(ButtonStyle::Segment))
            .toggled(selected)
            .disabled(option.disabled);
            if let Some(handler) = self.on_select.clone().filter(|_| !selected) {
                let id = option.id.clone();
                button = button.on_click(move |_, window, cx| handler(&id, window, cx));
            }
            let button = match option.icon {
                Some(icon) => button.child(Icon::new(icon).size(IconSize::Medium).color(color)),
                None => button.child(Label::new(option.label.clone()).color(color)),
            }
            .when_some(option.count, |el, count| {
                el.child(Label::new(count).color(TextColor::Muted))
            });
            if self.full_width {
                let button = button.full_width().center_content();
                return div().flex_1().child(button).into_any_element();
            }
            match option.icon {
                Some(_) => div()
                    .id(SharedString::from(format!("{}-{}-tip", self.id, option.id)))
                    .tooltip(Tooltip::text(option.label))
                    .child(button)
                    .into_any_element(),
                None => button.into_any_element(),
            }
        });
        div()
            .id(self.id.clone())
            .role(Role::RadioGroup)
            .aria_label(self.name)
            .h_flex()
            .flex_none()
            .when(self.full_width, |el| el.w_full())
            .when(self.chips, |el| el.flex_wrap().gap_1())
            .when(!self.chips, |el| {
                el.gap_0p5().p_0p5().rounded(radius::MD).bg(track)
            })
            .children(segments)
    }
}
