//! Panels the web app has that the native client does not implement yet.
//! Each holds its rail tab and dock slot (same ids, icons and default docks
//! as `panel-registry.ts`) and shows "Coming soon" until it is built.

use gpui::{App, Context, IntoElement, ParentElement, Render, SharedString, Styled, Window};
use nerve_ui::prelude::*;

use crate::shell::dock::DockSide;
use crate::shell::panel::{Panel, panel_header};

macro_rules! placeholder_panel {
    ($name:ident, $id:literal, $title:literal, $icon:ident, $side:ident) => {
        #[derive(Default)]
        pub struct $name;

        impl Panel for $name {
            const ID: &'static str = $id;
            const ICON: IconName = IconName::$icon;
            const DEFAULT_SIDE: DockSide = DockSide::$side;

            fn title(&self, _cx: &App) -> SharedString {
                $title.into()
            }
        }

        impl Render for $name {
            fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                coming_soon($title, IconName::$icon, cx)
            }
        }
    };
}

placeholder_panel!(FilesPanel, "files", "Files", FolderTree, Left);
placeholder_panel!(SearchPanel, "search", "Search", Search, Left);
placeholder_panel!(LaunchesPanel, "launches", "Launches", Terminal, Left);
placeholder_panel!(GitPanel, "git", "Git Changes", GitBranch, Right);
placeholder_panel!(
    PullRequestsPanel,
    "pull-requests",
    "Pull Requests",
    GitPullRequest,
    Right
);
placeholder_panel!(NotesPanel, "notes", "Scratch Notes", NotebookPen, Right);

fn coming_soon(title: &'static str, icon: IconName, _cx: &App) -> impl IntoElement {
    v_flex()
        .size_full()
        .child(panel_header(title, None, []))
        .child(
            v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_2()
                .px_4()
                .child(
                    Icon::new(icon)
                        .size(IconSize::Large)
                        .color(TextColor::Placeholder),
                )
                .child(Label::new("Coming soon").color(TextColor::Muted)),
        )
}
