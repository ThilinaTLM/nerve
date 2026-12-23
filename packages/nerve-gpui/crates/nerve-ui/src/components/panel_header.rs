use gpui::{
    AnyElement, App, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString, Styled,
    Window, div, prelude::FluentBuilder, rems,
};

use crate::label::{Label, TextColor};
use crate::style::{ControlSize, h_flex};

/// The header row of a dock panel or popover: title, optional muted count
/// (or meta text) and actions.
///
/// The default is the web's `PanelHeader`: 28px tall, the count right after
/// the title and the actions pushed to the end. [`PanelHeader::popover`] is
/// the popover panel header: at least 32px, the title truncating and the
/// count at the end, before the actions.
#[derive(IntoElement)]
pub struct PanelHeader {
    title: SharedString,
    leading: Option<AnyElement>,
    count: Option<SharedString>,
    actions: Vec<AnyElement>,
    popover: bool,
}

impl PanelHeader {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            leading: None,
            count: None,
            actions: Vec::new(),
            popover: false,
        }
    }

    /// A control before the title (a way back), in the popover variant.
    pub fn leading(mut self, leading: Option<AnyElement>) -> Self {
        self.leading = leading;
        self
    }

    pub fn count(mut self, count: impl Into<SharedString>) -> Self {
        self.count = Some(count.into());
        self
    }

    pub fn actions(mut self, actions: impl IntoIterator<Item = AnyElement>) -> Self {
        self.actions.extend(actions);
        self
    }

    /// The popover variant (see the type docs).
    pub fn popover(mut self) -> Self {
        self.popover = true;
        self
    }
}

impl RenderOnce for PanelHeader {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let title = Label::new(self.title).weight(FontWeight::MEDIUM);
        let count = self.count.map(|c| Label::new(c).color(TextColor::Muted));
        let has_actions = !self.actions.is_empty();
        let actions = h_flex().gap_0p5().children(self.actions);
        if self.popover {
            h_flex()
                .min_h(rems(2.))
                .gap_3()
                .map(|el| match self.leading {
                    Some(leading) => el.pl_1p5().gap_1p5().child(leading),
                    None => el.pl_2p5(),
                })
                .when(has_actions, |el| el.pr_1p5())
                .when(!has_actions, |el| el.pr_2p5())
                .py_1()
                .child(div().flex_1().min_w_0().child(title.truncate()))
                .children(count.map(|c| div().flex_none().child(c)))
                .when(has_actions, |el| el.child(actions))
        } else {
            h_flex()
                .flex_none()
                .h(ControlSize::Large.height())
                .px_2()
                .gap_1()
                .child(title)
                .children(count)
                .child(div().flex_1())
                .child(actions)
        }
    }
}
