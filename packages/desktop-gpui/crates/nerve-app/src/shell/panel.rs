//! Panels: views that live in a dock. A feature adds a panel by
//! implementing [`Panel`] and registering it with the workspace; the shell
//! handles placement, the rail tab, moving, hiding and persistence.

use gpui::{
    AnyElement, AnyView, App, Entity, FontWeight, IntoElement, ParentElement, Render, SharedString,
    Styled, div,
};
use nerve_ui::prelude::*;

use super::dock::DockSide;

pub trait Panel: Render + Sized + 'static {
    /// Stable id, used for persistence.
    const ID: &'static str;
    const ICON: IconName;
    const DEFAULT_SIDE: DockSide;

    fn title(&self, cx: &App) -> SharedString;

    /// Shown after the title, e.g. a count.
    fn count(&self, _cx: &App) -> Option<SharedString> {
        None
    }

    /// A dot on the rail tab: the panel wants attention.
    fn badge(&self, _cx: &App) -> bool {
        false
    }
}

/// An object-safe handle to a registered panel.
pub trait PanelHandle {
    fn id(&self) -> &'static str;
    fn icon(&self) -> IconName;
    fn default_side(&self) -> DockSide;
    fn title(&self, cx: &App) -> SharedString;
    fn badge(&self, cx: &App) -> bool;
    fn view(&self) -> AnyView;
}

impl<T: Panel> PanelHandle for Entity<T> {
    fn id(&self) -> &'static str {
        T::ID
    }

    fn icon(&self) -> IconName {
        T::ICON
    }

    fn default_side(&self) -> DockSide {
        T::DEFAULT_SIDE
    }

    fn title(&self, cx: &App) -> SharedString {
        self.read(cx).title(cx)
    }

    fn badge(&self, cx: &App) -> bool {
        self.read(cx).badge(cx)
    }

    fn view(&self) -> AnyView {
        self.clone().into()
    }
}

/// The header row every panel starts with: title, optional count, actions.
pub fn panel_header(
    title: impl Into<SharedString>,
    count: Option<SharedString>,
    actions: impl IntoIterator<Item = AnyElement>,
) -> impl IntoElement {
    h_flex()
        .flex_none()
        // The web's `PanelHeader`: 28px tall, 8px side insets, its
        // actions 2px apart.
        .h(ControlSize::Large.height())
        .px_2()
        .gap_1()
        .child(Label::new(title).weight(FontWeight::MEDIUM))
        .children(count.map(|c| Label::new(c).color(TextColor::Muted)))
        .child(div().flex_1())
        .child(h_flex().gap_0p5().children(actions))
}
