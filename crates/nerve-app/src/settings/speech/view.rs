//! Pieces both voice pages draw.

use gpui::{
    AnyElement, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder,
};
use nerve_ui::components::{
    Button, ButtonStyle, Callout, Confirm, ConfirmDialog, IconButton, PageItem,
};
use nerve_ui::prelude::*;
use nerve_ui::theme::Tone;
use serde_json::Value;

use super::catalog::Catalog;
use super::model;
use crate::settings::ui::progress_bar;

pub fn error_callouts(
    catalog: &Entity<Catalog>,
    cx: &gpui::App,
) -> Vec<(&'static str, AnyElement)> {
    catalog
        .read(cx)
        .errors
        .iter()
        .map(|(subject, error)| {
            let catalog = catalog.clone();
            let subject = subject.clone();
            let callout = Callout::new(
                SharedString::from(format!("voice-error-{subject}")),
                Tone::Destructive,
                error.clone(),
            )
            .action(
                Button::new(
                    SharedString::from(format!("voice-dismiss-{subject}")),
                    "Dismiss",
                )
                .style(ButtonStyle::Ghost)
                .on_click(move |_, _, cx| {
                    catalog.update(cx, |catalog, cx| {
                        catalog.errors.remove(&subject);
                        cx.notify();
                    })
                }),
            );
            ("", callout.into_any_element())
        })
        .collect()
}

/// The engine's state, with Unload while a model is loaded.
pub fn engine_line(catalog: &Entity<Catalog>, line: String, loaded: bool) -> AnyElement {
    let catalog = catalog.clone();
    div()
        .h_flex()
        .flex_wrap()
        .gap_2()
        .child(line)
        .when(loaded, |el| {
            el.child(
                Button::new("voice-unload", "Unload")
                    .style(ButtonStyle::Ghost)
                    .on_click(move |_, _, cx| catalog.update(cx, |c, cx| c.unload(cx))),
            )
        })
        .into_any_element()
}

/// A downloadable model: its status line, source, progress and the Download,
/// Cancel or Delete action. `turn_off` when it is the model in effect.
pub struct PackRow<'a> {
    pub pack: &'a Value,
    pub name: String,
    pub summary: String,
    pub turn_off: bool,
    /// Deleting it, said in the confirmation.
    pub delete_note: &'static str,
    /// Under the status line, such as the engine's state.
    pub extra: Option<AnyElement>,
}

impl PackRow<'_> {
    pub fn render(self, catalog: &Entity<Catalog>, item: PageItem, cx: &gpui::App) -> PageItem {
        let pack = self.pack;
        let id = model::text(pack, "id").to_string();
        let status = model::text(pack, "status").to_string();
        let downloading = catalog.read(cx).downloading();
        let muted_color = cx.theme().colors.text.muted;
        let source = model::source(pack).filter(|_| status != "unsupported");
        let progress = model::progress(pack);
        let button = |label: &'static str, verb: &str| {
            Button::new(
                SharedString::from(format!("pack-{id}-{verb}")),
                SharedString::from(label),
            )
            .style(ButtonStyle::Outlined)
        };
        let download = |label: &'static str, verb: &str| {
            let catalog = catalog.clone();
            let id = id.clone();
            button(label, verb)
                .disabled(downloading)
                .on_click(move |_, _, cx| catalog.update(cx, |c, cx| c.download(&id, cx)))
        };
        let below = div()
            .v_flex()
            .gap_1()
            .text_role(TextRole::Caption)
            .text_color(muted_color)
            .when(status != "failed", |el| {
                el.child(
                    div()
                        .h_flex()
                        .flex_wrap()
                        .gap_x_1()
                        // A no-break space keeps the separator off a line's start.
                        .child(div().min_w_0().child(match source {
                            Some(_) => format!("{}\u{a0}·", self.summary),
                            None => self.summary,
                        }))
                        .children(source.map(|(label, url)| {
                            div().h_flex().child(
                                div()
                                    .id(SharedString::from(format!("pack-{id}-source")))
                                    .role(gpui::Role::Link)
                                    .aria_label(SharedString::from(format!(
                                        "{label}: {}",
                                        self.name
                                    )))
                                    .tab_index(0)
                                    .cursor_pointer()
                                    .underline()
                                    .child(label)
                                    .on_click(move |_, _, cx| {
                                        cx.stop_propagation();
                                        crate::markdown::links::open_web(&url, cx)
                                    }),
                            )
                        })),
                )
            })
            .when(status == "failed", |el| {
                let error = pack["error"].as_str().unwrap_or("unknown error");
                el.child(format!("Download failed: {error}"))
            })
            .children(progress.map(|fraction| {
                progress_bar(
                    SharedString::from(format!("pack-{id}-progress")),
                    format!("{} download progress", self.name),
                    fraction,
                    cx,
                )
            }))
            .children(self.extra);
        let item = item.below(below);
        match status.as_str() {
            "not_installed" => item.action(download("Download", "download")),
            "failed" => item.action(download("Try again", "retry")),
            "downloading" => {
                let catalog = catalog.clone();
                let turn_off = self.turn_off;
                let id = id.clone();
                item.action(button("Cancel", "cancel").on_click(move |_, _, cx| {
                    catalog.update(cx, |c, cx| c.cancel(&id, turn_off, cx))
                }))
            }
            "installed" => {
                let catalog = catalog.clone();
                let turn_off = self.turn_off;
                let note = self.delete_note;
                let disk = pack["diskBytes"].as_u64();
                let name = self.name.clone();
                let id2 = id.clone();
                item.action(
                    IconButton::new(
                        SharedString::from(format!("pack-{id}-delete")),
                        IconName::Trash2,
                        format!("Delete {name}"),
                    )
                    .on_click(move |_, window: &mut Window, cx| {
                        let catalog = catalog.clone();
                        let id = id2.clone();
                        let freed = disk.map(|d| format!("{} are freed. ", model::bytes(d)));
                        let off = if turn_off { note } else { "" };
                        ConfirmDialog::open(
                            Confirm {
                                title: format!("Delete {name}?").into(),
                                description: Some(
                                    format!(
                                        "{off}{}You can download it again later.",
                                        freed.unwrap_or_default()
                                    )
                                    .into(),
                                ),
                                confirm_label: "Delete".into(),
                                destructive: true,
                            },
                            move |_, cx| catalog.update(cx, |c, cx| c.remove(&id, turn_off, cx)),
                            window,
                            cx,
                        );
                    }),
                )
            }
            _ => item,
        }
    }
}
