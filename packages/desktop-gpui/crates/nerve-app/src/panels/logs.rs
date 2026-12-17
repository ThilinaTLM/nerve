//! Client events: connection changes, notices, stream deliveries.

use gpui::{
    App, Context, Entity, InteractiveElement, IntoElement, ParentElement, Render, Role,
    SharedString, StatefulInteractiveElement, Styled, Window, div, uniform_list,
};
use nerve_ui::prelude::*;

use crate::shell::dock::DockSide;
use crate::shell::panel::{Panel, panel_header};
use crate::store::Store;

pub struct LogsPanel {
    store: Entity<Store>,
}

impl LogsPanel {
    pub fn new(store: Entity<Store>, cx: &mut Context<Self>) -> Self {
        cx.observe(&store, |_, _, cx| cx.notify()).detach();
        Self { store }
    }
}

impl Panel for LogsPanel {
    const ID: &'static str = "logs";
    const ICON: IconName = IconName::Terminal;
    const DEFAULT_SIDE: DockSide = DockSide::Bottom;

    fn title(&self, _cx: &App) -> SharedString {
        "Logs".into()
    }
}

impl Render for LogsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let lines: Vec<_> = self.store.read(cx).log.iter().cloned().collect();
        let count = Some(SharedString::from(lines.len().to_string()));
        v_flex()
            .size_full()
            .child(panel_header("Logs", count, []))
            .child(
                uniform_list("log-lines", lines.len(), move |range, _, _| {
                    range
                        .map(|ix| {
                            let line = &lines[ix];
                            h_flex()
                                .gap_3()
                                .px_3()
                                .text_role(TextRole::Code)
                                .child(
                                    Label::new(line.time.clone())
                                        .role(TextRole::Code)
                                        .color(TextColor::Muted),
                                )
                                .child(
                                    div().w(gpui::rems(3.5)).child(
                                        Label::new(line.kind)
                                            .role(TextRole::Code)
                                            .color(TextColor::Accent),
                                    ),
                                )
                                .child(
                                    Label::new(line.text.clone())
                                        .role(TextRole::Code)
                                        .truncate(),
                                )
                        })
                        .collect::<Vec<_>>()
                })
                .id("logs")
                .role(Role::Log)
                .aria_label("Logs")
                .flex_1(),
            )
    }
}
