//! Lucide icons (ISC), rendered as monochrome masks in the text colour.

use std::time::Duration;

use gpui::{
    Animation, AnimationExt, App, Hsla, IntoElement, Pixels, RenderOnce, Styled, Transformation,
    Window, percentage, px, svg,
};

use crate::theme::ActiveTheme;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IconName {
    ArrowUp,
    Brain,
    Check,
    ChevronDown,
    ChevronRight,
    Circle,
    CircleAlert,
    Ellipsis,
    FileText,
    Folder,
    FolderOpen,
    GitBranch,
    LoaderCircle,
    MessageSquare,
    PanelLeft,
    Pencil,
    Plus,
    Search,
    Settings,
    Square,
    Terminal,
    TriangleAlert,
    Wrench,
    X,
}

impl IconName {
    pub fn path(self) -> &'static str {
        match self {
            IconName::ArrowUp => "icons/arrow-up.svg",
            IconName::Brain => "icons/brain.svg",
            IconName::Check => "icons/check.svg",
            IconName::ChevronDown => "icons/chevron-down.svg",
            IconName::ChevronRight => "icons/chevron-right.svg",
            IconName::Circle => "icons/circle.svg",
            IconName::CircleAlert => "icons/circle-alert.svg",
            IconName::Ellipsis => "icons/ellipsis.svg",
            IconName::FileText => "icons/file-text.svg",
            IconName::Folder => "icons/folder.svg",
            IconName::FolderOpen => "icons/folder-open.svg",
            IconName::GitBranch => "icons/git-branch.svg",
            IconName::LoaderCircle => "icons/loader-circle.svg",
            IconName::MessageSquare => "icons/message-square.svg",
            IconName::PanelLeft => "icons/panel-left.svg",
            IconName::Pencil => "icons/pencil.svg",
            IconName::Plus => "icons/plus.svg",
            IconName::Search => "icons/search.svg",
            IconName::Settings => "icons/settings.svg",
            IconName::Square => "icons/square.svg",
            IconName::Terminal => "icons/terminal.svg",
            IconName::TriangleAlert => "icons/triangle-alert.svg",
            IconName::Wrench => "icons/wrench.svg",
            IconName::X => "icons/x.svg",
        }
    }
}

#[derive(IntoElement)]
pub struct Icon {
    name: IconName,
    size: Pixels,
    color: Option<Hsla>,
}

impl Icon {
    pub fn new(name: IconName) -> Self {
        Self {
            name,
            size: px(16.),
            color: None,
        }
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
}

impl RenderOnce for Icon {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = self.color.unwrap_or(cx.theme().colors.muted_foreground);
        svg()
            .path(self.name.path())
            .flex_none()
            .size(self.size)
            .text_color(color)
    }
}

/// The shared loading indicator.
#[derive(IntoElement)]
pub struct Spinner {
    size: Pixels,
    color: Option<Hsla>,
}

impl Spinner {
    pub fn new() -> Self {
        Self {
            size: px(14.),
            color: None,
        }
    }

    pub fn size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    pub fn color(mut self, color: Hsla) -> Self {
        self.color = Some(color);
        self
    }
}

impl Default for Spinner {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderOnce for Spinner {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let color = self.color.unwrap_or(cx.theme().colors.muted_foreground);
        svg()
            .path(IconName::LoaderCircle.path())
            .flex_none()
            .size(self.size)
            .text_color(color)
            .with_animation(
                "spinner",
                Animation::new(Duration::from_millis(900)).repeat(),
                |svg, delta| svg.with_transformation(Transformation::rotate(percentage(delta))),
            )
    }
}
