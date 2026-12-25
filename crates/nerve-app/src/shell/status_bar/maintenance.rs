//! The cleanup the server is running, as a status bar item with its progress
//! (the web's `MaintenanceStatus`).

use gpui::prelude::FluentBuilder as _;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, rems};
use nerve_client::contracts::operations::{MaintenanceCancel, MaintenanceGet};
use nerve_client::contracts::{MaintenanceCancelParams, MaintenanceOperation};
use nerve_ui::prelude::*;
use serde_json::Value;

use super::{Pop, StatusBar, chip_button, header, panel};
use crate::settings::storage::maintenance;
use crate::settings::ui::progress_bar;

fn operation_of(value: &Value) -> Option<MaintenanceOperation> {
    serde_json::from_value(value.get("operation")?.clone()).ok()
}

/// `Cleaning up 3/10`, or without a count while it is not known.
fn label(operation: &MaintenanceOperation) -> String {
    match operation.total_items {
        Some(total) => format!("Cleaning up {}/{total}", operation.completed_items),
        None => "Cleanup in progress".into(),
    }
}

impl StatusBar {
    pub(super) fn load_maintenance(&mut self, cx: &mut Context<Self>) {
        let workbench = self.hub.read(cx).workbench.clone();
        cx.spawn(async move |this, cx| {
            match workbench
                .request_json::<MaintenanceGet>(Value::Object(Default::default()))
                .await
            {
                Ok(value) => {
                    let _ = this.update(cx, |this, cx| {
                        this.maintenance.apply(operation_of(&value));
                        cx.notify();
                    });
                }
                Err(e) => log::debug!("maintenance.get: {e}"),
            }
        })
        .detach();
    }

    pub(super) fn maintenance_notice(&mut self, data: &Value, cx: &mut Context<Self>) {
        if let Some(operation) = operation_of(data) {
            self.maintenance.apply(Some(operation));
            cx.notify();
        }
    }

    fn stop_maintenance(&mut self, cx: &mut Context<Self>) {
        let Some(operation) = self.maintenance.operation() else {
            return;
        };
        let params = MaintenanceCancelParams {
            operation_id: operation.id.clone(),
        };
        let workbench = self.hub.read(cx).workbench.clone();
        cx.spawn(async move |this, cx| {
            let reply = workbench.request::<MaintenanceCancel>(&params).await;
            let _ = this.update(cx, |this, cx| match reply {
                Ok(_) => this.load_maintenance(cx),
                Err(e) => this.hub.update(cx, |hub, cx| {
                    hub.fail("Could not stop cleanup", e, cx);
                }),
            });
        })
        .detach();
    }

    /// Shown only while a cleanup runs; its outcome is on the Storage page.
    pub(super) fn maintenance_popover(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let operation = self.maintenance.operation()?;
        if !maintenance::is_active(operation) {
            return None;
        }
        let label = label(operation);
        let open = self.open == Some(Pop::Maintenance);
        let trigger = chip_button("status-maintenance", label.clone())
            .expanded(open)
            .selected(open)
            .child(
                h_flex()
                    .gap_1p5()
                    .child(Spinner::new().size(IconSize::Small))
                    .child(div().max_w(rems(10.)).truncate().child(label)),
            )
            .on_click(cx.listener(|this, _, _, cx| this.toggle(Pop::Maintenance, cx)));
        let content = open.then(|| {
            let summary = maintenance::summary(operation);
            let muted = |text: String| Label::new(text).color(TextColor::Muted);
            let stopping = operation.cancellation_requested;
            panel(rems(20.))
                .child(header("Maintenance", None))
                .child(
                    v_flex()
                        .px_3()
                        .pb_2()
                        .gap_2()
                        .child(Label::new(summary.title))
                        .children(
                            operation
                                .project
                                .as_ref()
                                .map(|p| muted(p.name.to_string())),
                        )
                        .children(maintenance::progress(operation).map(|fraction| {
                            progress_bar("status-cleanup", "Cleanup progress", fraction, cx)
                        }))
                        .children(summary.text.map(muted))
                        .when(operation.cancellable, |el| {
                            let label = if stopping {
                                "Stopping"
                            } else if operation.current_item.is_some() {
                                "Stop after this conversation"
                            } else {
                                "Stop after this item"
                            };
                            el.child(
                                h_flex()
                                    .gap_2()
                                    .child(
                                        Button::new("status-cleanup-stop", label)
                                            .style(ButtonStyle::Outlined)
                                            .disabled(stopping)
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.stop_maintenance(cx)
                                            })),
                                    )
                                    .child(muted("Removed data stays removed.".into())),
                            )
                        }),
                )
        });
        Some(
            Popover::new("status-maintenance-popover", trigger)
                .placement(PopoverPlacement::AboveEnd)
                .arrow(true)
                .when_some(content, |p, content| p.content(content))
                .on_dismiss(self.dismiss(cx))
                .into_any_element(),
        )
    }
}
