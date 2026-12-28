//! Extension direct tools: the catalog of the views they declare (fetched
//! once from `tool.list`, as the web's `setExtensionTools`), and the card
//! body that renders each section by its declared type
//! (`ExtensionToolView.svelte`, `ExtensionSection.svelte`).
//!
//! Tables reuse the Markdown table grid (header, zebra rows, horizontal
//! scroll) instead of a second table component.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;
use web_time::Instant;

use gpui::{
    AnyElement, App, ElementId, Global, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder,
};
use nerve_ui::prelude::*;
use serde_json::{Value, json};

use super::super::select::slots;
use super::artifacts;
use super::card::{OpenTarget, caption, note, section};
use super::output::{Direction, OutputBlock};
use super::presentation::COLLAPSED_LINES;
use super::presentation::extension::{
    DisplayTable, ExtensionBody, ExtensionFallback, ExtensionToolDecl, display_links,
    display_table, extension_body, hostname, section_artifacts,
};
use super::presentation::view::{ExtensionSection, ExtensionView};
use crate::hub::DaemonAccess;
use crate::markdown::MarkdownDoc;

/// A failed `tool.list` is tried again after this long.
const RETRY_AFTER: Duration = Duration::from_secs(30);

enum Load {
    Idle,
    Loading,
    Loaded,
    Failed(Instant),
}

/// The direct tools extensions contribute, with the view each declares.
pub struct ExtensionTools {
    tools: HashMap<String, Rc<ExtensionToolDecl>>,
    load: Load,
    /// Bumped when the catalog changes, so cached presentations refresh.
    generation: u64,
}

impl Default for ExtensionTools {
    fn default() -> Self {
        Self {
            tools: HashMap::new(),
            load: Load::Idle,
            generation: 0,
        }
    }
}

impl Global for ExtensionTools {}

impl ExtensionTools {
    /// The view `name` declares, when an extension contributes it. Starts
    /// loading the catalog on first use.
    pub fn declared(name: &str, cx: &mut App) -> Option<Rc<ExtensionToolDecl>> {
        let catalog = cx.default_global::<Self>();
        let start = match catalog.load {
            Load::Idle => true,
            Load::Failed(at) => at.elapsed() >= RETRY_AFTER,
            Load::Loading | Load::Loaded => false,
        };
        let found = catalog.tools.get(name).cloned();
        if start {
            Self::load(cx);
        }
        found
    }

    /// Sets the catalog from a `tool.list` result (the tools fixture,
    /// which has no daemon).
    pub fn install(list: &Value, cx: &mut App) {
        let catalog = cx.default_global::<Self>();
        catalog.tools = tools_of(list);
        catalog.load = Load::Loaded;
        catalog.generation += 1;
    }

    pub fn generation(cx: &App) -> u64 {
        cx.try_global::<Self>().map_or(0, |c| c.generation)
    }

    fn load(cx: &mut App) {
        let Some(access) = cx.try_global::<DaemonAccess>().cloned() else {
            return;
        };
        cx.default_global::<Self>().load = Load::Loading;
        cx.spawn(async move |cx| {
            let result = access
                .client
                .request_json::<nerve_client::contracts::operations::ToolList>(json!({}))
                .await;
            cx.update(|cx| {
                let catalog = cx.default_global::<Self>();
                match result {
                    Ok(value) => {
                        catalog.tools = tools_of(&value);
                        catalog.load = Load::Loaded;
                        catalog.generation += 1;
                        cx.refresh_windows();
                    }
                    Err(e) => {
                        tracing::warn!("tool.list: {e}");
                        catalog.load = Load::Failed(Instant::now());
                    }
                }
            });
        })
        .detach();
    }
}

/// Extension tools of a `tool.list` result: those with an `extension`.
fn tools_of(value: &Value) -> HashMap<String, Rc<ExtensionToolDecl>> {
    value
        .get("tools")
        .and_then(Value::as_array)
        .map(|tools| {
            tools
                .iter()
                .filter(|t| t.get("extension").is_some_and(Value::is_string))
                .filter_map(|t| {
                    let name = t.get("name")?.as_str()?.to_string();
                    Some((name, Rc::new(ExtensionToolDecl::from_view(t.get("view")))))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The body's sheet sections. `completed` words an empty result.
pub fn render(
    id: &str,
    view: &ExtensionView,
    completed: bool,
    expanded: bool,
    cx: &App,
) -> Vec<AnyElement> {
    let body: ExtensionBody = extension_body(view, completed);
    let mut out = Vec::new();
    for ix in &body.sections {
        let section_data = &view.sections[*ix];
        let label = body.labelled.then(|| section_data.label.clone()).flatten();
        if let Some(part) = render_section(id, *ix, section_data, view, label, expanded, cx) {
            out.push(part);
        }
    }
    if !body.other_artifacts.is_empty() {
        let list: Vec<_> = body
            .other_artifacts
            .iter()
            .map(|ix| &view.artifacts[*ix])
            .collect();
        out.push(artifacts::list(&format!("{id}:other"), &list, cx));
    }
    match body.fallback {
        ExtensionFallback::ResultText(text) => out.push(
            section()
                .child(
                    OutputBlock::new(ElementId::Name(format!("{id}:ext-result").into()), text)
                        .direction(Direction::Head)
                        .expanded(expanded)
                        .selectable(cx),
                )
                .into_any_element(),
        ),
        ExtensionFallback::NoOutput => out.push(note("No output.", cx)),
        ExtensionFallback::None => {}
    }
    out
}

fn render_section(
    id: &str,
    ix: usize,
    data: &ExtensionSection,
    view: &ExtensionView,
    label: Option<String>,
    expanded: bool,
    cx: &App,
) -> Option<AnyElement> {
    let key = |part: &str| ElementId::Name(format!("{id}:ext:{ix}:{part}").into());
    let text = data.value.as_str().unwrap_or("");
    let labelled = |el: gpui::Div| el.when_some(label.clone(), |el, l| el.child(caption(l, cx)));
    let empty_list = matches!(data.kind.as_str(), "links" | "table")
        && data.value.as_array().is_some_and(Vec::is_empty);
    Some(match data.kind.as_str() {
        _ if empty_list => labelled(section())
            .text_role(TextRole::Ui)
            .text_color(cx.theme().colors.text.muted)
            .child("No results.")
            .into_any_element(),
        "links" => {
            let links = display_links(&data.value);
            if links.is_empty() {
                return None;
            }
            let shown = if expanded {
                links.len()
            } else {
                links.len().min(COLLAPSED_LINES)
            };
            let c = cx.theme().colors.clone();
            labelled(v_flex().w_full().min_w_0().py_1())
                .when(label.is_some(), |el| el.pt_2())
                .children(links.into_iter().take(shown).enumerate().map(|(n, link)| {
                    let target = OpenTarget::Url(link.url.clone());
                    let hover_bg = c.ghost.hover;
                    v_flex()
                        .id(key(&format!("link{n}")))
                        .role(gpui::Role::Link)
                        .aria_label(SharedString::from(link.title.clone()))
                        .w_full()
                        .min_w_0()
                        .gap_0p5()
                        .px_2p5()
                        .py_1p5()
                        .cursor_pointer()
                        .hover(move |st| st.bg(hover_bg))
                        .tooltip(Tooltip::text(link.url.clone()))
                        .on_click(move |_, _, cx| target.open(cx))
                        .child(
                            h_flex()
                                .w_full()
                                .min_w_0()
                                .items_baseline()
                                .gap_2()
                                .text_role(TextRole::Ui)
                                .child(
                                    div()
                                        .flex_none()
                                        .w(gpui::rems(1.))
                                        .flex()
                                        .justify_end()
                                        .font_mono()
                                        .text_color(c.text.muted)
                                        .child((n + 1).to_string()),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_color(c.text.default)
                                        .child(slots::line(0, link.title.clone(), true, cx)),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .font_mono()
                                        .text_color(c.text.muted)
                                        .child(hostname(&link.url)),
                                ),
                        )
                        .when_some(link.snippet.clone(), |el, snippet| {
                            el.child(
                                div()
                                    .pl(gpui::rems(1.5))
                                    .text_role(TextRole::Ui)
                                    .text_color(c.text.muted)
                                    .line_clamp(2)
                                    .child(slots::line(1, snippet, false, cx)),
                            )
                        })
                }))
                .into_any_element()
        }
        "table" => {
            let table = display_table(&data.value)?;
            let rows = if expanded {
                table.rows.len()
            } else {
                table.rows.len().min(COLLAPSED_LINES)
            };
            labelled(section())
                .text_role(TextRole::Body)
                .child(slots::markdown(
                    &MarkdownDoc::new(&table_markdown(&table, rows), false),
                    cx,
                ))
                .into_any_element()
        }
        "artifacts" => {
            let shown: Vec<_> = section_artifacts(data, view)
                .into_iter()
                .map(|ix| &view.artifacts[ix])
                .collect();
            if shown.is_empty() {
                return None;
            }
            v_flex()
                .w_full()
                .min_w_0()
                .when_some(label.clone(), |el, l| {
                    el.child(div().px_2p5().pt_2().child(caption(l, cx)))
                })
                .child(artifacts::list(&format!("{id}:ext:{ix}"), &shown, cx))
                .into_any_element()
        }
        // Streaming: follow the end of the text.
        _ if data.live && !text.is_empty() => labelled(section())
            .child(
                OutputBlock::new(key("live"), text.to_string())
                    .direction(Direction::Tail)
                    .live(true)
                    .selectable(cx),
            )
            .into_any_element(),
        "markdown" if !text.is_empty() => {
            if expanded {
                labelled(section().p_3())
                    .text_role(TextRole::Body)
                    .child(slots::markdown(&MarkdownDoc::new(text, false), cx))
                    .into_any_element()
            } else {
                labelled(section())
                    .child(
                        OutputBlock::new(key("markdown"), text.to_string())
                            .language(Some("markdown"))
                            .direction(Direction::Head)
                            .selectable(cx),
                    )
                    .into_any_element()
            }
        }
        "text" if !text.is_empty() => labelled(section())
            .child(
                OutputBlock::new(key("text"), text.to_string())
                    .direction(Direction::Head)
                    .expanded(expanded)
                    .selectable(cx),
            )
            .into_any_element(),
        _ => return None,
    })
}

/// Escapes text for a Markdown table cell, so cells show literally.
fn cell_markdown(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\n' | '\r' => out.push(' '),
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '|' | '#' | '~' | '!' | '&' => {
                out.push('\\');
                out.push(ch);
            }
            ch => out.push(ch),
        }
    }
    if out.trim().is_empty() {
        // An empty cell still needs content for the row to parse.
        return " ".into();
    }
    out
}

/// The first `rows` rows of `table` as a GFM table.
fn table_markdown(table: &DisplayTable, rows: usize) -> String {
    let line = |cells: &mut dyn Iterator<Item = String>| {
        format!("| {} |", cells.collect::<Vec<_>>().join(" | "))
    };
    let mut out = vec![
        line(&mut table.columns.iter().map(|c| cell_markdown(c))),
        line(&mut table.columns.iter().map(|_| "---".to_string())),
    ];
    for row in table.rows.iter().take(rows) {
        out.push(line(&mut row.iter().map(|c| cell_markdown(c))));
    }
    out.join("\n")
}

#[cfg(test)]
#[path = "tests/extension.rs"]
mod tests;
