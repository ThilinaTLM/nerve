use serde_json::json;

use super::*;
use crate::views::transcript::tools::presentation::tests::{call, parse};
use crate::views::transcript::tools::presentation::view::ToolView;

#[test]
fn artifacts_are_named_inside_their_directory() {
    let row = call(
        "python_exec",
        json!({ "code": "plot()" }),
        json!({ "content": "done", "exitCode": 0, "details": {
            "artifactDir": "/tmp/nerve-python-artifacts/run1/",
            "artifacts": [
                { "path": "/tmp/nerve-python-artifacts/run1/plots/chart.PNG", "size": 2048 },
                { "path": "/elsewhere/data.csv" },
            ] } }),
    );
    let ToolView::Python(view) = parse(&row) else {
        panic!("wrong kind")
    };
    let summary: Vec<_> = view
        .artifacts
        .iter()
        .map(|a| (a.handle.as_str(), a.media_type.as_str(), a.bytes))
        .collect();
    assert_eq!(
        summary,
        [
            ("plots/chart.PNG", "image/png", 2048),
            ("data.csv", "text/csv", 0)
        ]
    );
}
