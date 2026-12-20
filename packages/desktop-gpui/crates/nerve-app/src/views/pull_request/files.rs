//! The Files changed tab: the changed files beside the selected file's diff.
//! A port of `PrFilesTab.svelte`; the diff is the shared [`DiffView`]. The
//! list is flat (directory dimmed before the name) rather than the web's
//! tree.

use gpui::{
    AnyElement, Context, ElementId, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, rems,
};
use nerve_client::contracts::{GithubPrFile, GithubPrFileStatus};
use nerve_ui::components::ScrollbarExt;
use nerve_ui::prelude::*;
use nerve_ui::{FileIcon, IconSize};

use super::{PrTab, PullRequestPane};
use crate::github::detail::{file_status_letter, file_status_title};

fn status_tone(status: GithubPrFileStatus) -> Tone {
    match status {
        GithubPrFileStatus::Added => Tone::Success,
        GithubPrFileStatus::Removed => Tone::Destructive,
        GithubPrFileStatus::Renamed | GithubPrFileStatus::Copied => Tone::Info,
        _ => Tone::Warning,
    }
}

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
        let handle = self.files_scroll.clone();
        let list = v_flex()
            .py_1()
            .children(
                files
                    .files
                    .iter()
                    .map(|file| self.file_row(file, selected.as_ref() == Some(&file.path), cx)),
            )
            .when(files.truncated, |el| {
                el.child(div().px_3().py_2().text_color(c.warning.fg).child(format!(
                    "Partial list: {} of {} files.",
                    files.files.len(),
                    files.total_count
                )))
            });
        h_flex()
            .size_full()
            .items_stretch()
            .child(
                div()
                    .relative()
                    .flex_none()
                    .w(rems(20.))
                    .h_full()
                    .border_r_1()
                    .border_color(c.border.variant)
                    .child(
                        div()
                            .id("pr-files-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&handle)
                            .child(list),
                    )
                    .vertical_scrollbar("pr-files-scrollbar", &handle),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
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

    fn file_row(&self, file: &GithubPrFile, selected: bool, cx: &mut Context<Self>) -> AnyElement {
        let c = cx.theme().colors.clone();
        let (dir, name) = match file.path.rsplit_once('/') {
            Some((dir, name)) => (format!("{dir}/"), name.to_string()),
            None => (String::new(), file.path.clone()),
        };
        let path = file.path.clone();
        let tone = status_tone(file.status);
        let (selected_bg, hover) = (c.element.selected, c.ghost.hover);
        h_flex()
            .id(ElementId::Name(format!("pr-file-{}", file.path).into()))
            .gap_1p5()
            .h(rems(1.625))
            .px_2()
            .cursor_pointer()
            .text_role(TextRole::Ui)
            .when(selected, move |el| el.bg(selected_bg))
            .when(!selected, move |el| el.hover(move |s| s.bg(hover)))
            .tooltip(Tooltip::text(format!(
                "{}\n{}",
                file.path,
                file_status_title(file.status)
            )))
            .on_click(cx.listener(move |this, _, _, cx| this.select_file(path.clone(), cx)))
            .child(FileIcon::new(&name, false, false).size(IconSize::Medium))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(div().flex_none().text_color(c.text.muted).child(dir))
                    .child(div().flex_none().child(name)),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap_1()
                    .child(
                        div()
                            .text_color(c.success.fg)
                            .child(format!("+{}", file.additions)),
                    )
                    .child(
                        div()
                            .text_color(c.destructive.fg)
                            .child(format!("\u{2212}{}", file.deletions)),
                    )
                    .child(
                        div()
                            .w(rems(0.75))
                            .flex()
                            .justify_center()
                            .text_color(cx.theme().status(tone).fg)
                            .child(file_status_letter(file.status)),
                    ),
            )
            .into_any_element()
    }
}
