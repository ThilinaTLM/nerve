//! "Repair configuration" for a profile file (the web's
//! `ConfigurationRepairDialog`): preview a complete replacement, then confirm.

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement,
    Render, Styled, Subscription, WeakEntity, Window, div,
};
use nerve_ui::components::{Callout, DialogShell, DialogSize, ModalLayer, ModalOptions};
use nerve_ui::prelude::*;
use serde_json::{Value, json};

use super::page::ProfilesPage;
use super::repair::Repair;
use crate::settings::api::Method;
use crate::settings::layered::Layer;
use crate::settings::ui::EntityRow;

struct RepairDialog {
    page: WeakEntity<ProfilesPage>,
    focus: FocusHandle,
    target: Value,
    /// "profile:name · scope".
    described: String,
    text: Entity<TextArea>,
    repair: Repair,
    parse_error: Option<&'static str>,
    /// The text the preview was made of; an edit drops it.
    previewed: String,
    _subscription: Subscription,
}

impl Focusable for RepairDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl ProfilesPage {
    pub(super) fn repair(&mut self, item: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.row_of(item) else {
            return;
        };
        let layer = if row.origin == super::catalog::Origin::Project {
            Layer::Project
        } else {
            Layer::User
        };
        let Some(scope) = self.scope_of_layer(layer, cx) else {
            return;
        };
        let name = row.entry.name.clone();
        let replacement = row.definition().cloned().unwrap_or_else(|| {
            json!({
                "schemaVersion": 1,
                "name": name,
                "whenToUse": "Use when recovering this profile.",
                "usableBy": self.kind.key(),
                "instructions": "",
            })
        });
        let mut described = format!("profile:{name} · {}", row.origin.key());
        if let Some(project) = scope["projectId"].as_str() {
            described = format!("{described}:{project}");
        }
        let target = json!({ "document": "profile", "scope": scope, "name": name });
        let text = serde_json::to_string_pretty(&replacement).unwrap_or_default();
        let page = cx.weak_entity();
        let view = cx.new(|cx: &mut Context<RepairDialog>| {
            let input = cx.new(|cx| {
                TextArea::new(cx)
                    .accessible_name("Replacement JSON")
                    .tab_stop()
            });
            input.update(cx, |input, cx| input.set_text(text.clone(), cx));
            let subscription = cx.observe(&input, |this: &mut RepairDialog, input, cx| {
                if input.read(cx).text() != this.previewed {
                    this.repair.dismiss();
                    this.parse_error = None;
                }
                cx.notify();
            });
            RepairDialog {
                page,
                focus: cx.focus_handle(),
                target,
                described,
                text: input,
                repair: Repair::default(),
                parse_error: None,
                previewed: text,
                _subscription: subscription,
            }
        });
        ModalLayer::open(
            view.clone(),
            ModalOptions {
                keep_on_outside_click: true,
                on_close: None,
            },
            window,
            cx,
        );
        let focus = view.read(cx).focus.clone();
        window.focus(&focus, cx);
    }
}

impl RepairDialog {
    fn preview(&mut self, cx: &mut Context<Self>) {
        let text = self.text.read(cx).text().to_string();
        self.parse_error = None;
        let Ok(replacement) = serde_json::from_str::<Value>(&text) else {
            self.parse_error = Some("Enter valid JSON before previewing.");
            cx.notify();
            return;
        };
        let Ok(api) = self
            .page
            .read_with(cx, |page, cx| page.documents.read(cx).api())
        else {
            return;
        };
        let Some(generation) = self.repair.start_preview() else {
            return;
        };
        self.previewed = text;
        let reply = api.call(
            Method::RepairPreview,
            json!({ "target": self.target, "replacement": replacement }),
        );
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| {
                this.repair.previewed(generation, result);
                cx.notify();
            });
        })
        .detach();
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        let Ok(api) = self
            .page
            .read_with(cx, |page, cx| page.documents.read(cx).api())
        else {
            return;
        };
        let Some(request) = self.repair.start_apply() else {
            return;
        };
        let reply = api.call(Method::RepairApply, request);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| {
                if this.repair.applied(result) {
                    let _ = this.page.update(cx, |page, cx| page.load(cx).detach());
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for RepairDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut body = v_flex()
            .gap_2()
            .child(EntityRow::new("Repair target", self.described.clone()));
        let error = self
            .parse_error
            .map(str::to_string)
            .or_else(|| self.repair.error.clone());
        if let Some(error) = error {
            body = body.child(Callout::new("repair-error", Tone::Destructive, error));
        }
        let text = |value: &Value| value.as_str().unwrap_or("").to_string();
        if let Some(result) = &self.repair.result {
            let backup = result["backupPath"]
                .as_str()
                .unwrap_or("No original file")
                .to_string();
            body = body
                .child(Callout::new(
                    "repair-saved",
                    Tone::Success,
                    "Repair saved. Trust was not granted by this repair.",
                ))
                .child(EntityRow::new("Original-byte backup", backup))
                .child(EntityRow::new("Receipt", text(&result["receiptPath"])))
                .child(EntityRow::new(
                    "Directory durability",
                    text(&result["durability"]),
                ));
        } else {
            body = body
                .child("Replacement JSON")
                .child(TextInput::new(&self.text).min_lines(10.).max_lines(14.));
            if let Some(preview) = &self.repair.preview {
                let paths = preview["changedPaths"].as_array().into_iter().flatten();
                body = body
                    .child(EntityRow::new(
                        "Source digest",
                        text(&preview["sourceDigest"]),
                    ))
                    .child(EntityRow::new(
                        "Candidate digest",
                        text(&preview["candidateDigest"]),
                    ))
                    .child("Changed fields")
                    .children(paths.map(|path| {
                        let path = text(path);
                        div().child(if path.is_empty() {
                            "/".to_string()
                        } else {
                            path
                        })
                    }));
                let diagnostics: Vec<String> = preview["resolution"]["diagnostics"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|d| format!("{}: {}", text(&d["code"]), text(&d["pointer"])))
                    .collect();
                if !diagnostics.is_empty() {
                    body = body.child(Callout::new(
                        "repair-diagnostics",
                        Tone::Warning,
                        diagnostics.join(" · "),
                    ));
                }
            }
        }
        let done = self.repair.result.is_some();
        let mut shell =
            DialogShell::new("profile-repair-dialog", &self.focus, "Repair configuration")
                .size(DialogSize::Default)
                .description(
                    "Preview a complete replacement; omitted fields are removed. Only explicit \
             confirmation writes it with an original-byte backup and receipt. Dismissal does not \
             repair, reset or grant trust.",
                )
                .child(body)
                .footer(
                    Button::new("repair-dismiss", if done { "Close" } else { "Dismiss" })
                        .style(ButtonStyle::Outlined)
                        .disabled(self.repair.busy)
                        .on_click(|_, window, cx| ModalLayer::close(window, cx)),
                );
        if !done {
            let confirm = if self.repair.busy {
                "Working…"
            } else {
                "Confirm repair"
            };
            shell = shell
                .footer(
                    Button::new("repair-preview", "Preview repair")
                        .style(ButtonStyle::Outlined)
                        .disabled(self.repair.busy)
                        .on_click(cx.listener(|this, _, _, cx| this.preview(cx))),
                )
                .footer(
                    Button::new("repair-confirm", confirm)
                        .style(ButtonStyle::Solid)
                        .disabled(!self.repair.can_apply())
                        .on_click(cx.listener(|this, _, _, cx| this.apply(cx))),
                );
        }
        shell
    }
}
