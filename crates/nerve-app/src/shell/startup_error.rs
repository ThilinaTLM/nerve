//! The window of an app that could not use or start a daemon: why, what to
//! copy, where the logs are, and a way out.

use std::path::PathBuf;

use gpui::prelude::*;
use gpui::{Context, FontWeight, IntoElement, Render, SharedString, Window, div, rems};
use nerve_ui::components::CopyButton;
use nerve_ui::prelude::*;
use nerve_ui::style::FONT_MONO;

use crate::shell::startup_failure::leave;

pub struct StartupError {
    home: PathBuf,
    message: SharedString,
}

impl StartupError {
    pub fn new(home: PathBuf, message: String) -> Self {
        Self {
            home,
            message: message.into(),
        }
    }
}

impl Render for StartupError {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let logs = self.home.join("logs");
        let diagnostics = format!("{}\nLogs: {}", self.message, logs.display());
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p_6()
            .bg(c.surface.editor)
            .text_color(c.text.default)
            .child(
                v_flex()
                    .w_full()
                    .max_w(rems(36.))
                    .gap_3()
                    .child(
                        Label::new("Nerve is unavailable")
                            .role(TextRole::Heading)
                            .weight(FontWeight::MEDIUM),
                    )
                    .child(Label::new(self.message.clone()))
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_role(TextRole::Caption)
                            .text_color(c.text.muted)
                            .child(SharedString::from(format!("Logs: {}", logs.display()))),
                    )
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_2()
                            .child(leave())
                            .child(div().flex_1())
                            .child(
                                CopyButton::new("startup-error-copy", diagnostics)
                                    .label("Copy diagnostics"),
                            )
                            .child(
                                Button::new("startup-error-home", "Open folder")
                                    .style(ButtonStyle::Outlined)
                                    .on_click({
                                        let home = self.home.clone();
                                        move |_, _, cx| cx.open_with_system(&home)
                                    }),
                            ),
                    ),
            )
    }
}
