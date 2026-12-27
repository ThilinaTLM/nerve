//! Script and extension tool samples for the tools fixture
//! (`NERVE_GPUI_FIXTURE_TOOLS`), mirroring the web's design-lab gallery
//! (`tool-card-view-fixtures.ts`) so both can be compared side by side:
//! quick_script calls with SDK rows, edits, artifacts and planned
//! operations; a python_exec run that timed out with artifacts; extension
//! tools with links, a table, labelled Markdown and live sections.

use serde_json::{Value, json};

pub struct ScriptSample {
    pub tool: &'static str,
    pub args: Value,
    pub result: Value,
    /// Live output of the running state: `(stream, chunk)`.
    pub live: Vec<(&'static str, String)>,
    pub supervision: Option<Value>,
}

fn sample(tool: &'static str, args: Value, result: Value) -> ScriptSample {
    ScriptSample {
        tool,
        args,
        result,
        live: Vec::new(),
        supervision: None,
    }
}

const ACME_SCRIPT: &str = "const open = await acme.items.search({\n  jql: \"project = NERVE AND status = 'In Progress' ORDER BY updated DESC\",\n  maxResults: 20,\n});\nfor (const issue of open.issues.slice(0, 3)) {\n  const full = await acme.items.get(issue.key);\n  console.log(issue.key, full.status, full.assignee ?? \"unassigned\");\n}\nawait acme.items.get(\"NERVE-9999\");";

const EDIT_SCRIPT: &str = "files.edit({\n  paths: [\"src/lib/presentation/cards/*.svelte\"],\n  edits: [{ oldText: \"text-primary\", newText: \"text-muted-foreground\" }],\n});\nconst chart = await charts.render({ kind: \"bar\", data });\nawait artifacts.write(\"chart.png\", chart);\njira.issues.create({ project: \"SCRUM\", summary: \"Tone pass\" });";

const EDIT_DIFF: &str = "--- src/lib/presentation/cards/MetaChip.svelte\n+++ src/lib/presentation/cards/MetaChip.svelte\n@@ -12,3 +12,3 @@\n const tones = {\n-  accent: \"text-primary\",\n+  accent: \"text-muted-foreground\",\n   muted: \"text-muted-foreground\",\n--- src/lib/presentation/cards/StatusGlyph.svelte\n+++ src/lib/presentation/cards/StatusGlyph.svelte\n@@ -30,4 +30,5 @@\n <span\n-  class=\"text-primary\"\n+  class=\"text-muted-foreground\"\n+  aria-hidden=\"true\"\n >\n   {glyph}\n[diff truncated; full diff: artifact:edit-1.diff]";

const PYTHON_SCRIPT: &str = "import json, pathlib, time\n\nroot = pathlib.Path(\"src/lib/presentation/tools\")\nviews = sorted(p.name for p in root.glob(\"tool-call/*ToolView.svelte\"))\nprint(json.dumps({\"views\": len(views)}))\nfor name in views[:4]:\n    print(\" \", name)\ntime.sleep(120)";

const EXPLANATION: &str = "The screenshot shows a **transcript column** with three tool cards.\n\n- Each card has a header row\n- a recessed sheet\n- and a footer of metadata chips.";

/// A live `sdk_calls` line.
fn call_event(value: Value) -> String {
    format!("{value}\n")
}

pub fn samples() -> Vec<ScriptSample> {
    let mut acme = sample(
        "quick_script",
        json!({ "code": ACME_SCRIPT, "timeout": 120 }),
        json!({
            "content": "NERVE-412 In Progress Ada Lovelace\nNERVE-398 In Progress unassigned\nNERVE-377 In Progress Grace Hopper",
            "details": { "status": "completed", "durationMs": 1840, "memoryUsedBytes": 2400000, "hostCalls": [
                { "method": "acme.items.search", "summary": "project = NERVE AND status = 'In Progress' …", "outcome": "completed", "durationMs": 412 },
                { "method": "acme.items.get", "summary": "NERVE-412", "outcome": "completed", "durationMs": 233 },
                { "method": "acme.items.get", "summary": "NERVE-398", "outcome": "completed", "durationMs": 198 },
                { "method": "acme.items.get", "summary": "NERVE-377", "outcome": "completed", "durationMs": 221 },
                { "method": "acme.items.get", "summary": "NERVE-9999", "outcome": "failed",
                  "error": "Issue does not exist or you do not have permission", "durationMs": 156 },
                { "method": "acme.items.delete", "summary": "NERVE-1", "outcome": "denied",
                  "error": "Denied by the permission policy", "targets": ["acme:item/NERVE-1"], "durationMs": 2 },
                { "method": "acme.items.get", "summary": "NERVE-2", "outcome": "completed", "durationMs": 90 },
            ] },
        }),
    );
    acme.live = vec![
        (
            "sdk_calls",
            call_event(
                json!({ "phase": "started", "seq": 0, "method": "acme.items.search", "summary": "project = NERVE …" }),
            ),
        ),
        (
            "sdk_calls",
            call_event(
                json!({ "phase": "finished", "seq": 0, "method": "acme.items.search", "summary": "project = NERVE …", "outcome": "completed", "durationMs": 412 }),
            ),
        ),
        (
            "sdk_calls",
            call_event(
                json!({ "phase": "started", "seq": 1, "method": "acme.items.get", "summary": "NERVE-412" }),
            ),
        ),
    ];

    let mut edit = sample(
        "quick_script",
        json!({ "code": EDIT_SCRIPT, "timeout": 120 }),
        json!({
            "content": "ok, no output (the last expression was undefined or empty)",
            "details": { "status": "completed", "durationMs": 96, "created": ["SCRUM-6"],
                "artifacts": [
                    { "handle": "artifact:chart.png", "path": "/tmp/nerve-fixture/chart.png", "bytes": 18234,
                      "mediaType": "image/png", "width": 640, "height": 360 },
                    { "handle": "artifact:edit-1.diff", "path": "/tmp/nerve-fixture/edit-1.diff", "bytes": 912,
                      "mediaType": "text/x-diff" },
                    { "handle": "artifact:report.csv", "path": "/tmp/nerve-fixture/report.csv", "bytes": 2048,
                      "mediaType": "text/csv" },
                ],
                "hostCalls": [
                    { "method": "files.edit", "summary": "src/lib/presentation/cards/*.svelte", "outcome": "completed",
                      "durationMs": 41, "edit": { "files": 2, "added": 3, "removed": 2, "diff": EDIT_DIFF,
                                                  "diffFile": "artifact:edit-1.diff" } },
                    { "method": "artifacts.write", "summary": "artifact:chart.png", "outcome": "completed", "durationMs": 3 },
                    { "method": "jira.issues.create", "summary": "SCRUM-6", "outcome": "completed", "durationMs": 120 },
                ] },
        }),
    );
    edit.supervision = Some(json!({
        "decision": "allow", "suggestedRules": [], "authority": {},
        "operations": [
            { "operation": "files.edit", "targets": ["file:src/lib/presentation/cards/*.svelte"], "targetsKnown": true, "count": 1 },
            { "operation": "jira.issues.create", "targets": ["jira:project/SCRUM"], "targetsKnown": false, "count": 1 },
        ],
    }));

    let failed = sample(
        "quick_script",
        json!({ "code": "await acme.items.get(\"NERVE-9999\");", "timeout": 120 }),
        json!({
            "content": "Error: Issue does not exist or you do not have permission",
            "details": { "status": "timed_out", "durationMs": 120000, "hostCalls": [] },
        }),
    );

    let mut python = sample(
        "python_exec",
        json!({ "code": PYTHON_SCRIPT, "timeout": 60, "allowFileWrite": false }),
        json!({
            "content": "{\"views\": 31}\n  AskUserToolView.svelte\n  BashToolView.svelte\n  EditToolView.svelte\n  FindToolView.svelte\nTimed out after 60s.",
            "exitCode": 137,
            "details": { "durationMs": 60000, "timedOut": true, "timeoutKilled": true, "signal": "SIGKILL",
                "inputMode": "inline", "artifactDir": "/tmp/nerve-python-artifacts/run1",
                "artifacts": [
                    { "path": "/tmp/nerve-python-artifacts/run1/views.json", "size": 812 },
                    { "path": "/tmp/nerve-python-artifacts/run1/plots/views.png", "size": 20480 },
                ],
                "streams": { "stdout": { "truncated": true, "lines": 6 }, "stderr": { "lines": 1 } } },
        }),
    );
    python.live = vec![
        ("stdout", "{\"views\": 31}\n".into()),
        (
            "stdout",
            "  AskUserToolView.svelte\n  BashToolView.svelte\n".into(),
        ),
        (
            "stderr",
            "\u{1b}[33mwarning:\u{1b}[0m slow filesystem\n".into(),
        ),
    ];

    let links = sample(
        "web_search",
        json!({ "query": "svelte 5 runes $state deep reactivity", "max_results": 5 }),
        json!({ "content": "2 results", "details": { "extension": "web", "tool": "web_search", "sections": [
            { "id": "results", "type": "links", "value": [
                { "title": "$state • Svelte Docs", "url": "https://svelte.dev/docs/svelte/$state",
                  "snippet": "$state creates reactive state. Arrays and plain objects are turned into deeply reactive proxies." },
                { "title": "Understanding Svelte 5 reactivity: a long-form walkthrough of runes, signals, and fine-grained updates",
                  "url": "https://example.com/blog/svelte-5-reactivity-walkthrough-with-a-very-long-path/that/keeps/going",
                  "snippet": "A deep dive into how signals replaced stores." } ] } ] } }),
    );

    let table = sample(
        "release_notes",
        json!({ "query": "release versions", "since": "2025-01" }),
        json!({ "content": "3 rows", "details": { "extension": "web", "tool": "release_notes",
            "sections": [
                { "id": "rows", "type": "table", "label": "Versions", "value": [
                    { "name": "svelte", "version": "5.1.0", "released": "2025-01-12" },
                    { "name": "tailwindcss", "version": "4.0.2", "released": "2025-02-03" },
                    { "name": "vite", "version": "6.2.0", "released": "2025-02-20" } ] },
                { "id": "notes", "type": "markdown", "label": "Notes",
                  "value": "# Release notes\n\n- Faster **startup**\n- Fixed `tool` cards\n\nSee [the docs](https://example.com)." },
                { "id": "files", "type": "artifacts", "label": "Files", "value": ["artifact:versions.csv"] } ],
            "artifacts": [
                { "handle": "artifact:versions.csv", "path": "/tmp/nerve-fixture/versions.csv", "bytes": 96, "mediaType": "text/csv" },
                { "handle": "artifact:raw.json", "path": "/tmp/nerve-fixture/raw.json", "bytes": 4096, "mediaType": "application/json" } ] } }),
    );

    let mut explain = sample(
        "explain_image",
        json!({ "path": "docs/screenshots/transcript.png", "prompt": "layout" }),
        json!({ "content": EXPLANATION, "details": { "extension": "vision-demo", "tool": "explain_image",
            "sections": [{ "id": "explanation", "type": "markdown", "label": "Explanation", "value": EXPLANATION }] } }),
    );
    explain.live = vec![
        ("thinking", "Looking at the card layout.".into()),
        ("explanation", "The screenshot shows".into()),
    ];

    vec![acme, edit, failed, python, links, table, explain]
}

/// The `tool.list` entries the extension samples declare (the gallery's
/// `setExtensionTools`).
pub fn tool_list() -> Value {
    json!({ "tools": [
        { "name": "web_search", "extension": "web", "view": {
            "header": { "argument": "query" }, "meta": ["max_results"],
            "sections": [{ "id": "results", "type": "links" }] } },
        { "name": "release_notes", "extension": "web" },
        { "name": "explain_image", "extension": "vision-demo", "view": {
            "header": { "argument": "path", "format": "path" }, "meta": ["prompt"],
            "sections": [
                { "id": "thinking", "type": "text", "label": "Thinking", "live": "transient" },
                { "id": "explanation", "type": "markdown", "label": "Explanation", "live": "stream" } ] } },
    ] })
}
