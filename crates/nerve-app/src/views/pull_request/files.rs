//! The Files changed tab: the changed files as a tree beside the selected
//! file's diff. A port of `PrFilesTab.svelte`; the diff is the shared
//! [`DiffView`](crate::diff_view::DiffView).

use gpui::{
    AnyElement, Context, IntoElement, ParentElement, Styled, div, prelude::FluentBuilder, relative,
    rems,
};
use nerve_ui::components::panel_scroll_body;
use nerve_ui::phone::touch_sizes;
use nerve_ui::prelude::*;

use super::{PrTab, PullRequestPane};

impl PullRequestPane {
    pub(super) fn files_tab(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let Some(files) = self.files.data.clone() else {
            return if self.files.failed {
                self.unavailable("Changed files", PrTab::Files, cx)
            } else {
                self.skeleton("Loading changed files", 6, cx)
            };
        };
        let selected = self.selected_file.clone();
        let current = selected
            .as_ref()
            .and_then(|p| files.files.iter().find(|f| &f.path == p))
            .cloned();
        let handle = self.file_tree.read(cx).scroll_handle().clone();
        // Side by side, or on a phone one above the other.
        let phone = touch_sizes();
        h_flex()
            .size_full()
            .items_stretch()
            .when(phone, |el| el.flex_col())
            .child(
                v_flex()
                    .flex_none()
                    .w(rems(20.))
                    .h_full()
                    .pt_1()
                    .border_r_1()
                    .border_color(c.border.variant)
                    .when(phone, |el| {
                        el.w_full().h(relative(0.35)).border_r_0().border_b_1()
                    })
                    .bg(c.surface.chrome)
                    .child(panel_scroll_body(
                        "pr-files-scrollbar",
                        &handle,
                        self.file_tree.clone(),
                    ))
                    .when(files.truncated, |el| {
                        el.child(div().px_3().py_2().text_color(c.warning.fg).child(format!(
                            "Partial list: {} of {} files.",
                            files.files.len(),
                            files.total_count
                        )))
                    }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .when(!phone, |el| el.h_full())
                    .when_some(current, |el, file| {
                        el.child(
                            h_flex()
                                .flex_none()
                                .gap_2()
                                .px_3()
                                .py_1p5()
                                .border_b_1()
                                .border_color(c.border.variant)
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .font_mono()
                                        .child(file.path.clone()),
                                )
                                .when_some(file.previous_path.clone(), |el, from| {
                                    el.child(
                                        div()
                                            .flex_none()
                                            .text_color(c.text.muted)
                                            .child(format!("from {from}")),
                                    )
                                }),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .bg(c.surface.well)
                            .child(self.diff_view.clone()),
                    ),
            )
            .into_any_element()
    }
}
