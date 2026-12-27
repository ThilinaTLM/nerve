//! Mermaid diagrams: merman renders the source to SVG (in the app's theme
//! and font), gpui's SVG renderer rasterizes it, and [`MermaidCanvas`] shows
//! it with pan, zoom and the web's toolbars.

mod canvas;
mod diagrams;
mod render;

pub use canvas::{MermaidCanvas, OpenInTab};
pub use diagrams::{Diagram, diagram};
pub use render::diagram_svg_renderer;

/// A fenced code block's language names a Mermaid diagram.
pub fn is_mermaid(language: &str) -> bool {
    language.trim().eq_ignore_ascii_case("mermaid")
}

/// A centre tab's title for a diagram: its kind, from the first keyword
/// after any frontmatter and comments.
pub fn title(source: &str) -> String {
    let mut lines = source.lines().map(str::trim).filter(|l| !l.is_empty());
    let mut first = lines.next();
    if first == Some("---") {
        first = lines
            .by_ref()
            .find(|l| *l == "---")
            .and_then(|_| lines.next());
    }
    let keyword = first
        .into_iter()
        .chain(lines)
        .find(|line| !line.starts_with("%%"))
        .and_then(|line| line.split_whitespace().next())
        .unwrap_or("");
    let kind = match keyword.trim_end_matches(';') {
        "flowchart" | "graph" | "flowchart-elk" => "Flowchart",
        "sequenceDiagram" => "Sequence diagram",
        "classDiagram" | "classDiagram-v2" => "Class diagram",
        "stateDiagram" | "stateDiagram-v2" => "State diagram",
        "erDiagram" => "ER diagram",
        "gantt" => "Gantt chart",
        "pie" => "Pie chart",
        "journey" => "User journey",
        "gitGraph" => "Git graph",
        "mindmap" => "Mind map",
        "timeline" => "Timeline",
        _ => "Diagram",
    };
    kind.to_string()
}

#[cfg(test)]
#[path = "tests/mod.rs"]
mod tests;
