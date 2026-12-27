use gpui::{
    AnyElement, App, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString, Styled,
    Window, div, prelude::FluentBuilder, rems,
};

use crate::Tone;
use crate::icon::{Icon, IconName};
use crate::label::TextColor;
use crate::style::{IconSize, StyledExt, TextRole};
use crate::theme::ActiveTheme;

/// The muted caption above a group of rows (sentence case, as in the web
/// app), with an optional leading icon and count.
#[derive(IntoElement)]
pub struct GroupLabel {
    label: SharedString,
    icon: Option<IconName>,
    count: Option<usize>,
    trailing: Option<AnyElement>,
    dense: bool,
    flush: bool,
    tone: Option<Tone>,
}

impl GroupLabel {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            icon: None,
            count: None,
            trailing: None,
            dense: false,
            flush: false,
            tone: None,
        }
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Colours the whole label, for a group that asks for action.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = Some(tone);
        self
    }

    pub fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    /// An element (a badge, an action) at the end of the row; the label
    /// truncates before it.
    pub fn trailing(mut self, el: impl IntoElement) -> Self {
        self.trailing = Some(el.into_any_element());
        self
    }

    /// Tight padding for popover lists, where the label sits right above
    /// its rows.
    pub fn dense(mut self) -> Self {
        self.dense = true;
        self
    }

    /// The web's `GroupLabel` as is: caption type at regular weight and no
    /// padding of its own, for owners that place it (the conversation list).
    pub fn flush(mut self) -> Self {
        self.flush = true;
        self
    }
}

impl RenderOnce for GroupLabel {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let muted = cx.theme().colors.text.muted;
        let color = self.tone.map_or(muted, |tone| cx.theme().status(tone).fg);
        let icon_color = self.tone.map_or(TextColor::Muted, TextColor::from);
        div()
            .h_flex()
            .gap_1p5()
            .when(self.dense && !self.flush, |el| {
                // With an icon, the icon sits over the row icons below (a
                // row's border and `px_2` put them at 9px).
                el.py_0p5()
                    .when(self.icon.is_some(), |el| el.px(rems(0.5625)))
                    .when(self.icon.is_none(), |el| el.px_1p5())
            })
            .when(!self.dense && !self.flush, |el| el.px_2().pt_2p5().pb_1())
            .text_role(if self.flush {
                TextRole::Caption
            } else {
                TextRole::Ui
            })
            .text_color(color)
            .when_some(self.icon, |el, icon| {
                // In a box as wide as a row's icon, so the icons share a centre.
                el.child(
                    div()
                        .h_flex()
                        .flex_none()
                        .justify_center()
                        .w(IconSize::Medium.rems())
                        .child(Icon::new(icon).size(IconSize::XSmall).color(icon_color)),
                )
            })
            .child(
                div()
                    .when(!self.dense && !self.flush, |el| {
                        el.font_weight(FontWeight::MEDIUM)
                    })
                    .when(self.trailing.is_some(), |el| el.min_w_0().truncate())
                    .child(self.label),
            )
            .children(self.count.map(|n| n.to_string()))
            .children(
                self.trailing
                    .map(|el| div().ml_auto().flex_none().child(el)),
            )
    }
}
