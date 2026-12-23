//! Developer-only windows, opened by environment variables instead of the
//! workspace.

pub mod attention_preview;
pub mod editor_preview;
pub mod file_preview;
pub mod fixture;
pub mod fixture_folds;
pub mod fixture_messages;
pub mod fixture_scripts;
pub mod fixture_tools;
pub mod island_preview;
pub mod load_timing;
pub mod log_preview;
pub mod media_preview;
pub mod motion_demo;
pub mod pdf_preview;
pub mod pdf_text;
pub mod sections_preview;
pub mod tree_preview;

/// Starts the performance trace when built with `--features perf` and
/// `NERVE_GPUI_PERF=<file>` is set (`nerve_ui::perf`).
pub fn start_perf(_cx: &mut gpui::App) {
    #[cfg(feature = "perf")]
    nerve_ui::perf::start(_cx);
}

/// `NERVE_GPUI_REDUCE_MOTION=1` forces the reduced-motion setting on, for
/// checking that nothing requests animation frames (dev only).
pub fn apply_motion_override(cx: &mut gpui::App) {
    if std::env::var_os("NERVE_GPUI_REDUCE_MOTION").is_some_and(|v| v != "0") {
        cx.set_reduce_motion(true);
    }
}
