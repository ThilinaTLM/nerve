//! Extension tools: declared views, live sections (`tool-result-parser.test.ts`
//! "streams live sections of a running declared tool"), the section readers
//! (`extension-display.ts`) and the card body's choices.

use serde_json::{Value, json};

use super::*;
use crate::transcript::rows::ToolStatus;
use crate::views::transcript::tools::presentation::tests::call;
use crate::views::transcript::tools::presentation::view::ToolView;
use crate::views::transcript::tools::presentation::{PresentCtx, present};

fn viewer() -> ExtensionToolDecl {
    ExtensionToolDecl::from_view(Some(&json!({
        "header": { "argument": "path", "format": "path" },
        "meta": ["prompt"],
        "sections": [
            { "id": "thinking", "type": "text", "live": "transient" },
            { "id": "explanation", "type": "markdown", "label": "Explanation", "live": "stream" },
        ],
    })))
}

fn ctx(decl: &ExtensionToolDecl) -> PresentCtx<'_> {
    PresentCtx {
        cwd: "/workspace",
        queued_visible: true,
        extension: Some(decl),
    }
}

#[test]
fn a_tool_without_a_view_declares_one_text_section() {
    assert_eq!(
        ExtensionToolDecl::from_view(None),
        ExtensionToolDecl::fallback()
    );
    assert_eq!(
        ExtensionToolDecl::from_view(Some(&json!({ "sections": [] }))),
        ExtensionToolDecl::fallback()
    );
    let decl = viewer();
    assert_eq!(
        decl.header,
        Some(HeaderDecl {
            argument: "path".into(),
            path: true
        })
    );
    assert!(decl.sections.iter().all(|s| s.live));
}

#[test]
fn running_declared_tools_stream_their_live_sections() {
    let decl = viewer();
    let mut row = call("viewer", json!({ "path": "a.png" }), Value::Null);
    row.status = ToolStatus::Running;
    row.live_output.push(Some("thinking"), "hm");
    row.live_output.push(Some("explanation"), "A cat");
    let pres = present(&row, &ctx(&decl));
    let ToolView::Extension(view) = &pres.view else {
        panic!("wrong kind")
    };
    assert!(view.live);
    assert_eq!(
        view.sections
            .iter()
            .map(|s| (s.id.as_str(), s.value.as_str().unwrap()))
            .collect::<Vec<_>>(),
        [("thinking", "hm"), ("explanation", "A cat")]
    );
    assert_eq!(pres.chips[0].text, "generating");

    let done = call(
        "viewer",
        json!({ "path": "a.png" }),
        json!({ "content": "A cat.", "details": { "extension": "x", "tool": "viewer",
            "sections": [{ "id": "explanation", "type": "markdown", "value": "A cat." }] } }),
    );
    let pres = present(&done, &ctx(&decl));
    let ToolView::Extension(view) = &pres.view else {
        panic!("wrong kind")
    };
    assert!(!view.live);
    assert_eq!(view.sections[0].id, "explanation");
}

#[test]
fn declared_headers_and_facts_present_the_arguments() {
    let decl = viewer();
    let mut row = call(
        "viewer",
        json!({ "path": "/workspace/docs/a.png", "prompt": "layout", "other": 1 }),
        Value::Null,
    );
    row.status = ToolStatus::Running;
    let pres = present(&row, &ctx(&decl));
    let primary = pres.primary.unwrap();
    assert_eq!(primary.text, "docs/a.png");
    assert_eq!(primary.open_path.as_deref(), Some("/workspace/docs/a.png"));
    assert!(pres.chips.iter().any(|c| c.text == "prompt layout"));
    assert!(!pres.chips.iter().any(|c| c.text.starts_with("other")));
    // A declared tool shows the extension skeleton, not recorded arguments.
    assert!(pres.body.is_empty());
    assert!(pres.skeleton.is_some());

    let plain = ExtensionToolDecl::fallback();
    let row = call(
        "search",
        json!({ "query": "nerve", "limit": 3 }),
        Value::Null,
    );
    let mut row = row;
    row.status = ToolStatus::Running;
    let pres = present(&row, &ctx(&plain));
    assert_eq!(pres.primary.unwrap().text, "nerve");
    assert!(pres.chips.iter().any(|c| c.text == "limit 3"));
}

#[test]
fn links_accept_aliases_and_skip_entries_without_a_url() {
    let links = display_links(&json!([
        { "title": "T", "url": "https://a.test", "snippet": "S" },
        { "name": "N", "href": "https://b.test", "description": "D" },
        { "title": "no url" },
        "https://c.test",
    ]));
    assert_eq!(
        links,
        [
            DisplayLink {
                title: "T".into(),
                url: "https://a.test".into(),
                snippet: Some("S".into())
            },
            DisplayLink {
                title: "N".into(),
                url: "https://b.test".into(),
                snippet: Some("D".into())
            },
        ]
    );
    assert_eq!(
        display_links(&json!({ "url": "https://x.test" }))[0].title,
        "https://x.test"
    );
}

#[test]
fn tables_read_records_or_columns_and_rows() {
    let table = display_table(&json!([
        { "name": "svelte", "version": "5.1.0" },
        { "name": "vite", "released": 2025, "nested": { "a": 1 } },
    ]))
    .unwrap();
    assert_eq!(table.columns, ["name", "version", "released", "nested"]);
    assert_eq!(table.rows[1], ["vite", "", "2025", r#"{"a":1}"#]);

    let shaped =
        display_table(&json!({ "columns": ["a", "b"], "rows": [[1, "x"], "bad"] })).unwrap();
    assert_eq!(shaped.rows, [vec!["1", "x"], vec!["", ""]]);
    assert_eq!(display_table(&json!("text")), None);
    assert_eq!(display_table(&json!([1, 2])), None);

    let long = "x".repeat(250);
    let cut = &display_table(&json!([{ "a": long }])).unwrap().rows[0][0];
    assert_eq!(cut.chars().count(), 200);
    assert!(cut.ends_with('…'));
}

#[test]
fn artifact_handles_and_hostnames() {
    assert_eq!(
        display_artifact_handles(&json!(["artifact:a", { "handle": "artifact:b" }, 3])),
        ["artifact:a", "artifact:b"]
    );
    assert_eq!(
        display_artifact_handles(&json!("artifact:c")),
        ["artifact:c"]
    );
    assert_eq!(hostname("https://www.Example.com/path?q"), "example.com");
    assert_eq!(hostname("http://user@host.test:8080/x"), "host.test");
    assert_eq!(hostname("not a url"), "not a url");
}

fn section(id: &str, kind: &str, value: Value) -> ExtensionSection {
    ExtensionSection {
        id: id.into(),
        kind: kind.into(),
        label: Some(id.into()),
        value,
        live: false,
    }
}

fn artifact(handle: &str) -> super::super::view::Artifact {
    super::super::view::Artifact {
        handle: handle.into(),
        path: format!("/a/{handle}"),
        bytes: 3,
        media_type: "text/plain".into(),
        width: None,
        height: None,
    }
}

fn ext(sections: Vec<ExtensionSection>, artifacts: Vec<&str>, result_text: &str) -> ExtensionView {
    ExtensionView {
        tool_name: "t".into(),
        extension: "e".into(),
        sections,
        live: false,
        artifacts: artifacts.into_iter().map(artifact).collect(),
        result_text: result_text.into(),
    }
}

#[test]
fn the_body_shows_sections_with_values_and_falls_back_to_the_result() {
    let view = ext(
        vec![
            section("empty", "text", json!("")),
            section("notes", "markdown", json!("# Hi")),
            section("results", "links", json!([])),
        ],
        vec![],
        "agent text",
    );
    let body = extension_body(&view, true);
    assert_eq!(body.sections, [1, 2]);
    assert!(body.labelled);
    assert_eq!(body.fallback, ExtensionFallback::None);

    let bare = ext(
        vec![section("empty", "text", json!(""))],
        vec![],
        "agent text",
    );
    assert_eq!(
        extension_body(&bare, true).fallback,
        ExtensionFallback::ResultText("agent text".into())
    );
    let nothing = ext(vec![], vec![], "");
    assert_eq!(
        extension_body(&nothing, true).fallback,
        ExtensionFallback::NoOutput
    );
    assert_eq!(
        extension_body(&nothing, false).fallback,
        ExtensionFallback::None
    );
}

#[test]
fn artifacts_listed_by_a_section_are_not_listed_again() {
    let named = ext(
        vec![section("files", "artifacts", json!(["artifact:a"]))],
        vec!["artifact:a", "artifact:b"],
        "",
    );
    let body = extension_body(&named, true);
    assert_eq!(section_artifacts(&named.sections[0], &named), [0]);
    assert_eq!(body.other_artifacts, [1]);

    // A section naming none shows them all, so none are left over.
    let all = ext(
        vec![section("files", "artifacts", Value::Null)],
        vec!["artifact:a", "artifact:b"],
        "",
    );
    assert!(extension_body(&all, true).other_artifacts.is_empty());
    assert_eq!(section_artifacts(&all.sections[0], &all), [0, 1]);
}
