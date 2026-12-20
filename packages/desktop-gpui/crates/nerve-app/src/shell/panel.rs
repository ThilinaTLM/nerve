//! Panels: views that live in a dock. A feature adds a panel by
//! implementing [`Panel`] and registering it with the workspace; the shell
//! handles placement, the rail tab, moving, hiding and persistence.

use gpui::{AnyView, App, Entity, Render, SharedString};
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
