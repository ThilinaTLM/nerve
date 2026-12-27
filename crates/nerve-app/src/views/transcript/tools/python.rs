//! The python_exec card body (`PythonToolView.svelte`). The script (the
//! persistent argument section) and the combined stdout/stderr output come
//! from the shared sections (`Section::Code`, `Section::Output`: a live
//! terminal tail while running, `No output.` when a run printed nothing);
//! this adds the files the script wrote, which the web only counts in a chip.
//! Exit code, signal, duration, `timed out` and truncated streams are chips.

use gpui::{AnyElement, App};

use super::artifacts;
use super::presentation::view::PythonView;

/// Sheet sections after the output.
pub fn render(id: &str, view: &PythonView, cx: &App) -> Vec<AnyElement> {
    if view.artifacts.is_empty() {
        return Vec::new();
    }
    let list: Vec<_> = view.artifacts.iter().collect();
    vec![artifacts::list(&format!("{id}:python"), &list, cx)]
}
