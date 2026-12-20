//! The diff's floating chrome: path and stats at the top start; change
//! arrows, layout, find, Open file and the More menu at the top end; the find
//! panel under them. No full-width rows (docs/ui/floating-toolbars.md).

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString, Styled,
    anchored, deferred, div,
};
use nerve_ui::components::{
    ContextMenu, FloatingLayer, FloatingPanel, FloatingPanelSize, FloatingToolbar,
    FloatingToolbarButton, FloatingToolbarGroup, FloatingToolbarText, MenuEntry, SegmentOption,
    SegmentedControl, TextInput,
};
use nerve_ui::icon::IconName;
use nerve_ui::label::{Label, TextColor};
use nerve_ui::prelude::*;
use nerve_ui::theme::Tone;

use super::{DiffView, Layout, Loaded};

impl DiffView {
    pub(super) fn chrome(
        &self,
        loaded: &Loaded,
        layer: FloatingLayer,
        cx: &mut Context<Self>,
    ) -> FloatingLayer {
        let none = loaded.changes.is_empty();
        let layout = if self.layout == Layout::Split {
            "split"
        } else {
            "unified"
        };
        let view = cx.entity();
        let id = self.id.clone();

        let identity =
            FloatingToolbar::new(SharedString::from(format!("{id}-identity")), "Diff file").group(
                FloatingToolbarGroup::new()
                    .child(FloatingToolbarText::new(loaded.path.clone()))
                    .child(
                        h_flex()
                            .h(ControlSize::Small.height())
                            .px_1p5()
                            .gap_1()
                            .child(
                                Label::new(format!("+{}", loaded.model.additions))
                                    .color(TextColor::Status(Tone::Success)),
                            )
                            .child(
                                Label::new(format!("\u{2212}{}", loaded.model.deletions))
                                    .color(TextColor::Status(Tone::Destructive)),
                            ),
                    ),
            );

        let mut actions = FloatingToolbarGroup::new();
        if self.can_open {
            actions = actions.child(
                FloatingToolbarButton::new(SharedString::from(format!("{id}-open")), "Open file")
                    .icon(IconName::FileCode)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let line = this.open_line();
                        cx.emit(super::DiffViewEvent::OpenFile { line })
                    })),
            );
        }
        actions = actions
            .child(
                FloatingToolbarButton::new(SharedString::from(format!("{id}-find")), "Find")
                    .icon(IconName::Search)
                    .pressed(self.find.open)
                    .on_click(cx.listener(|this, _, window, cx| this.open_find(window, cx))),
            )
            .child(
                FloatingToolbarButton::new(SharedString::from(format!("{id}-more")), "More")
                    .icon(IconName::Ellipsis)
                    .on_click(cx.listener(|this, event: &gpui::ClickEvent, _, cx| {
                        this.menu = Some(event.position());
                        cx.notify();
                    })),
            );

        let bar = FloatingToolbar::new(
            SharedString::from(format!("{id}-controls")),
            "Diff controls",
        )
        .group(
            FloatingToolbarGroup::new()
                .child(
                    FloatingToolbarButton::new(
                        SharedString::from(format!("{id}-prev")),
                        "Previous change",
                    )
                    .icon(IconName::ChevronUp)
                    .disabled(none)
                    .on_click(cx.listener(|this, _, _, cx| this.step(false, cx))),
                )
                .child(
                    FloatingToolbarButton::new(
                        SharedString::from(format!("{id}-next")),
                        "Next change",
                    )
                    .icon(IconName::ChevronDown)
                    .disabled(none)
                    .on_click(cx.listener(|this, _, _, cx| this.step(true, cx))),
                ),
        )
        .group(
            FloatingToolbarGroup::new().child(
                SegmentedControl::new(SharedString::from(format!("{id}-layout")), "Diff layout")
                    .options([
                        SegmentOption::new("unified", "Unified"),
                        SegmentOption::new("split", "Split"),
                    ])
                    .selected(Some(layout))
                    .on_select(move |id, _, cx| {
                        let layout = if id.as_ref() == "split" {
                            Layout::Split
                        } else {
                            Layout::Unified
                        };
                        view.update(cx, |this, cx| this.set_layout(layout, cx));
                    }),
            ),
        )
        .group(actions);

        let mut layer = layer
            .top_start(identity)
            // Room for the rows' scrollbar lane.
            .top_end(div().pr_2().child(bar));
        if self.find.open {
            layer = layer.top_end_below(div().pr_2().child(self.find_panel(cx)));
        }
        layer
    }

    fn find_panel(&self, cx: &mut Context<Self>) -> FloatingPanel {
        let total = self.find.matches.len();
        let has_query = !self.find.input.read(cx).is_empty();
        let readout = match (has_query, total, self.find.current) {
            (false, ..) => String::new(),
            (true, 0, _) => "No results".to_string(),
            (true, _, current) => format!("{}/{total}", current.map_or(0, |c| c + 1)),
        };
        let id = self.id.clone();
        let item = |name: &str| SharedString::from(format!("{id}-find-{name}"));
        FloatingPanel::new(item("panel"), "Find in diff")
            .size(FloatingPanelSize::Medium)
            .child(
                h_flex()
                    .gap_0p5()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(TextInput::new(&self.find.input)),
                    )
                    .child(FloatingToolbarText::new(readout))
                    .child(
                        FloatingToolbarButton::new(item("both"), "Search the original side too")
                            .text("Old")
                            .pressed(self.find.both)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.find.both = !this.find.both;
                                this.search(cx)
                            })),
                    )
                    .child(
                        FloatingToolbarButton::new(item("prev"), "Previous match")
                            .icon(IconName::ArrowUp)
                            .shortcut("Shift+Enter")
                            .on_click(cx.listener(|this, _, _, cx| this.step_match(false, cx))),
                    )
                    .child(
                        FloatingToolbarButton::new(item("next"), "Next match")
                            .icon(IconName::ArrowDown)
                            .shortcut("Enter")
                            .on_click(cx.listener(|this, _, _, cx| this.step_match(true, cx))),
                    )
                    .child(
                        FloatingToolbarButton::new(item("close"), "Close")
                            .icon(IconName::X)
                            .shortcut("Esc")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.close_find(window, cx)),
                            ),
                    ),
            )
    }

    pub(super) fn more_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let position = self.menu?;
        let view = cx.entity();
        let expanded = !self.expanded.is_empty();
        let entries = vec![
            MenuEntry::item("Find", {
                let view = view.clone();
                move |window, cx| view.update(cx, |this, cx| this.open_find(window, cx))
            }),
            MenuEntry::item(
                if expanded {
                    "Fold unchanged"
                } else {
                    "Expand all unchanged"
                },
                {
                    let view = view.clone();
                    move |_, cx| view.update(cx, |this, cx| this.toggle_expand_all(cx))
                },
            ),
        ];
        let dismiss = view.clone();
        let out = view;
        Some(
            deferred(
                anchored().position(position).snap_to_window().child(
                    div()
                        .on_mouse_down_out(move |_, _, cx| {
                            out.update(cx, |this, cx| {
                                this.menu = None;
                                cx.notify();
                            })
                        })
                        .child(
                            ContextMenu::new("diff-more", entries).on_dismiss(move |_, cx| {
                                dismiss.update(cx, |this, cx| {
                                    this.menu = None;
                                    cx.notify();
                                })
                            }),
                        ),
                ),
            )
            .with_priority(1)
            .into_any_element(),
        )
    }
}
