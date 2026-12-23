//! The tools a server offers, by name (a tooltip has each description), from
//! connecting to it; or why it did not connect (the web's `McpToolsSection`).

use std::rc::Rc;

use gpui::{
    App, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement, Styled, Window, div,
};
use nerve_ui::components::{Badge, Callout, SettingsSection};
use nerve_ui::prelude::*;

use super::state::TestResult;

type Action = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct ToolsSection {
    /// Absent until the first test.
    pub result: Option<TestResult>,
    pub busy: bool,
    /// The request itself failed.
    pub error: Option<String>,
    pub on_test: Action,
    /// While connected: closes the connection (it reopens on next use).
    pub on_disconnect: Option<Action>,
}

/// The server's name and version and its resource count.
pub fn about(result: Option<&TestResult>) -> Option<String> {
    let Some(TestResult::Ok {
        server, resources, ..
    }) = result
    else {
        return None;
    };
    let server = server.as_ref().map(|s| format!("{} {}", s.name, s.version));
    let count = resources.len();
    let resources = (count > 0).then(|| {
        format!(
            "{count} {}",
            if count == 1 { "resource" } else { "resources" }
        )
    });
    let parts: Vec<String> = server.into_iter().chain(resources).collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

impl RenderOnce for ToolsSection {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let muted = cx.theme().colors.text.muted;
        let line =
            |text: &'static str| div().p_3().text_color(muted).child(text).into_any_element();
        let framed = |callout: Callout| div().w_full().p_2().child(callout).into_any_element();
        let tested = self.result.is_some() || self.error.is_some();
        let body = if self.busy {
            h_flex()
                .gap_2()
                .p_3()
                .text_color(muted)
                .child(Spinner::new().size(IconSize::Small))
                .child("Connecting. A local command may take a moment to start.")
                .into_any_element()
        } else if let Some(error) = self.error {
            framed(Callout::new("mcp-test-error", Tone::Destructive, error))
        } else {
            match &self.result {
                Some(TestResult::Failed { error }) => framed(
                    Callout::new("mcp-test-failed", Tone::Destructive, "Could not connect")
                        .text(error.clone()),
                ),
                Some(TestResult::Refused { reason }) => framed(Callout::new(
                    "mcp-test-refused",
                    Tone::Warning,
                    reason.clone(),
                )),
                Some(TestResult::Ok { tools, .. }) if !tools.is_empty() => h_flex()
                    .id("mcp-tools")
                    .flex_wrap()
                    .gap_1p5()
                    .p_3()
                    .children(tools.iter().enumerate().map(|(ix, tool)| {
                        let chip = div()
                            .id(("mcp-tool", ix))
                            .child(Badge::new(tool.name.clone()).mono(true));
                        match &tool.description {
                            Some(text) => {
                                chip.tooltip(Tooltip::text(SharedString::from(text.clone())))
                            }
                            None => chip,
                        }
                    }))
                    .into_any_element(),
                Some(TestResult::Ok { .. }) => line("This server offers no tools."),
                None => line("Test connects once to list its tools."),
            }
        };
        let mut section = SettingsSection::new("tools", "Tools").row(body);
        if let Some(about) = about(self.result.as_ref()) {
            section = section.description(about);
        }
        if let Some(disconnect) = self.on_disconnect {
            section = section.action(
                Button::new("mcp-disconnect", "Disconnect")
                    .icon(IconName::Unplug)
                    .size(ControlSize::Compact)
                    .disabled(self.busy)
                    .on_click(move |_, window, cx| disconnect(window, cx)),
            );
        }
        let test = self.on_test;
        section.action(
            Button::new("mcp-test", if tested { "Test again" } else { "Test" })
                .icon(IconName::RefreshCw)
                .size(ControlSize::Compact)
                .disabled(self.busy)
                .on_click(move |_, window, cx| test(window, cx)),
        )
    }
}
