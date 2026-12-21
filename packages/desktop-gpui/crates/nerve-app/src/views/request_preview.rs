//! The next request's system prompt and tool definitions in a centre tab
//! (the web's `SystemPromptPane`). The snapshot is captured when the composer's
//! context popover opens it and lives in the tab until the tab closes.

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Styled, Window, div, rems,
};
use nerve_ui::code_editor::CodeEditorPane;
use nerve_ui::components::{
    FloatingLayer, FloatingToolbar, FloatingToolbarButton, FloatingToolbarGroup,
    FloatingToolbarText,
};
use nerve_ui::prelude::*;
use serde::Deserialize;
use serde_json::Value;

use crate::code_syntax;
use crate::store::Store;
use crate::tabs::{PreviewSection, RequestPreviewTab};

/// Shown in both sections when the configuration cannot be previewed.
pub const UNAVAILABLE_TEXT: &str =
    "Configuration unavailable. Check scoped configuration diagnostics.";

/// A tool definition as the model receives it, from
/// `conversation.previewSystemPrompt`.
#[derive(Clone, Debug, Deserialize)]
pub struct PreviewTool {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub parameters: Value,
}

/// Renders tool definitions as one Markdown document: a heading per tool, its
/// description as the model reads it, then the parameter schema as JSON (the
/// web's `toolDefinitionsMarkdown`).
pub fn tool_definitions_markdown(tools: &[PreviewTool]) -> String {
    if tools.is_empty() {
        return "No tools are available for the next request.".to_string();
    }
    tools
        .iter()
        .map(|tool| {
            let parameters =
                serde_json::to_string_pretty(&tool.parameters).unwrap_or_else(|_| "{}".to_string());
            format!(
                "# {}\n\n{}\n\n```json\n{}\n```\n",
                tool.name,
                tool.description.trim(),
                parameters
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Builds the preview tab from a `conversation.previewSystemPrompt` result.
pub fn request_preview_tab(
    source_id: String,
    project_id: String,
    section: PreviewSection,
    result: &Value,
) -> RequestPreviewTab {
    if result.get("status").and_then(Value::as_str) != Some("available") {
        return RequestPreviewTab {
            source_id,
            project_id,
            section,
            system_prompt: UNAVAILABLE_TEXT.to_string(),
            tools_text: None,
            tool_count: None,
        };
    }
    let system_prompt = result
        .get("systemPrompt")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let tools = result
        .get("tools")
        .cloned()
        .and_then(|value| serde_json::from_value::<Vec<PreviewTool>>(value).ok());
    match tools {
        Some(tools) => RequestPreviewTab {
            source_id,
            project_id,
            section,
            system_prompt,
            tools_text: Some(tool_definitions_markdown(&tools)),
            tool_count: Some(tools.len()),
        },
        None => RequestPreviewTab {
            source_id,
            project_id,
            section,
            system_prompt,
            tools_text: None,
            tool_count: None,
        },
    }
}

/// A request-preview tab: a read-only Markdown editor over the captured
/// snapshot, with the System prompt / Tools switch floating at the top end.
pub struct RequestPreviewPane {
    /// The tab key's id (`preview:<source_id>`), for the section toggle.
    id: String,
    store: Entity<Store>,
    editor_pane: Entity<CodeEditorPane>,
    section: PreviewSection,
    tools_label: String,
    /// The section and text the editor last opened, so unrelated store
    /// notifications do not reset the cursor and scroll.
    shown: Option<(PreviewSection, String)>,
}

impl RequestPreviewPane {
    pub fn new(
        id: String,
        store: Entity<Store>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let editor_pane = cx.new(|cx| CodeEditorPane::new(code_syntax::factory(), window, cx));
        editor_pane.update(cx, |pane, cx| {
            pane.editor().update(cx, |editor, cx| {
                editor.set_read_only(true, cx);
                editor.set_soft_wrap(true, window, cx);
            });
        });
        Self {
            id,
            store,
            editor_pane,
            section: PreviewSection::SystemPrompt,
            tools_label: "Tools".to_string(),
            shown: None,
        }
    }

    /// Shows the current snapshot and section of `tab`.
    pub fn show(&mut self, tab: &RequestPreviewTab, window: &mut Window, cx: &mut Context<Self>) {
        self.section = tab.section;
        self.tools_label = tab.tools_label();
        let text = tab.text().to_string();
        let key = (tab.section, text);
        if self.shown.as_ref() == Some(&key) {
            return;
        }
        let text = key.1.clone();
        self.editor_pane.update(cx, |pane, cx| {
            pane.editor().update(cx, |editor, cx| {
                editor.open(&text, Some("markdown"), window, cx);
                editor.set_read_only(true, cx);
                editor.set_soft_wrap(true, window, cx);
            });
        });
        self.shown = Some(key);
        cx.notify();
    }

    fn section_toolbar(&self) -> FloatingToolbar {
        let section = self.section;
        let store = self.store.clone();
        let id = self.id.clone();
        let select = move |next: PreviewSection| {
            let (store, id) = (store.clone(), id.clone());
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
                store.update(cx, |store, cx| {
                    store.set_request_preview_section(&id, next, cx);
                });
            }
        };
        let system = select(PreviewSection::SystemPrompt);
        let tools = select(PreviewSection::Tools);
        FloatingToolbar::new("request-preview-sections", "Preview section").group(
            FloatingToolbarGroup::new()
                .label("Preview section")
                .child(
                    FloatingToolbarButton::new("request-preview-system-prompt", "System prompt")
                        .text("System prompt")
                        .pressed(section == PreviewSection::SystemPrompt)
                        .on_click(system),
                )
                .child(
                    FloatingToolbarButton::new("request-preview-tools", "Tool definitions")
                        .text(self.tools_label.clone())
                        .pressed(section == PreviewSection::Tools)
                        .on_click(tools),
                ),
        )
    }
}

impl Focusable for RequestPreviewPane {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.editor_pane.read(cx).focus_handle(cx)
    }
}

impl Render for RequestPreviewPane {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let toolbar = self.section_toolbar();
        let note = FloatingToolbar::new("request-preview-source", "Preview source").group(
            FloatingToolbarGroup::new().child(FloatingToolbarText::new(
                "Snapshot from when this pane was opened.",
            )),
        );
        let layer = FloatingLayer::new().top_start(note).top_end(toolbar);
        v_flex()
            .id("request-preview")
            .relative()
            .size_full()
            .min_h_0()
            .bg(c.surface.editor)
            // Clear of the floating toolbars above the text.
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .pt(rems(3.))
                    .child(self.editor_pane.clone()),
            )
            .child(layer)
    }
}

#[cfg(test)]
#[path = "tests/request_preview.rs"]
mod tests;
