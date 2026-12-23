//! Review and apply a changed agent profile (the dialog of the web's
//! `ProfileUpdateNotice.svelte`), opened from the bell. It applies only the
//! preview it shows.

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement,
    Render, SharedString, Styled, Subscription, Window, div, rems,
};
use nerve_client::Client;
use nerve_client::contracts::PermissionRuleSetListParams;
use nerve_client::contracts::operations::{ConversationSetAgentProfile, PermissionRuleSetList};
use nerve_ui::components::{Callout, DialogShell, DialogSize, ModalLayer, ModalOptions};
use nerve_ui::prelude::*;
use serde_json::{Value, json};

use crate::attention::profile_diff::{
    change_summary, change_value, field_name, with_rule_set_names,
};
use crate::attention::profiles::{ProfileUpdate, ProfileUpdates, look};
use crate::hub::Hub;

const CHANGED: &str = "Configuration changed since this preview. Review again before applying.";
const UNAVAILABLE: &str = "There is nothing to apply: the profile is unchanged again, or it is unavailable or waits for review.";
const CONFLICT: &str = "Profile requirement conflict: a model is missing or the required reasoning is unsupported by the effective model. Repair the definition or choose compatible underlying settings, then review again.";

pub struct ProfileReviewDialog {
    focus: FocusHandle,
    updates: Entity<ProfileUpdates>,
    client: Client,
    conversation_id: String,
    /// What the user sees, and what Apply sends.
    shown: ProfileUpdate,
    saving: bool,
    error: Option<SharedString>,
    /// (id, name) of the permission rule sets, once loaded.
    rule_sets: Vec<(String, String)>,
    requirements_open: bool,
    definition_open: bool,
    _subscription: Subscription,
}

/// Opens the review for `conversation_id`, if it still has an update.
pub fn open(hub: &Entity<Hub>, conversation_id: &str, window: &mut Window, cx: &mut App) {
    let (updates, client) = {
        let hub = hub.read(cx);
        (hub.profile_updates.clone(), hub.client())
    };
    let Some(shown) = updates.read(cx).get(conversation_id).cloned() else {
        return;
    };
    let view = cx.new(|cx| ProfileReviewDialog {
        focus: cx.focus_handle(),
        _subscription: cx.observe(&updates, |_, _, cx| cx.notify()),
        updates,
        client,
        conversation_id: conversation_id.to_string(),
        shown,
        saving: false,
        error: None,
        rule_sets: Vec::new(),
        requirements_open: false,
        definition_open: false,
    });
    view.update(cx, |view, cx| view.load_rule_sets(cx));
    ModalLayer::open(view, ModalOptions::default(), window, cx);
}

impl ProfileReviewDialog {
    fn load_rule_sets(&self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let params = PermissionRuleSetListParams::default();
            match client.request::<PermissionRuleSetList>(&params).await {
                Ok(list) => {
                    let _ = this.update(cx, |this, cx| {
                        this.rule_sets =
                            list.rule_sets.into_iter().map(|s| (s.id, s.name)).collect();
                        cx.notify();
                    });
                }
                Err(e) => log::warn!("permissionRuleSet.list: {e}"),
            }
        })
        .detach();
    }

    /// Whether what is shown is no longer what the daemon would apply.
    fn stale(&self, cx: &App) -> bool {
        let latest = self.updates.read(cx).get(&self.conversation_id);
        !latest.is_some_and(|latest| latest.same_as(&self.shown))
    }

    fn conflict(&self) -> bool {
        self.shown.preview["resolution"]["diagnostics"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|d| d["code"] == "unsupported-reasoning" || d["code"] == "model-required")
    }

    fn review_again(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let id = self.conversation_id.clone();
        self.saving = true;
        cx.spawn(async move |this, cx| {
            let found = look(&client, &id).await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                match found {
                    Ok(found) => {
                        this.error = None;
                        match &found {
                            Some(update) => this.shown = update.clone(),
                            None => this.error = Some(UNAVAILABLE.into()),
                        }
                        this.updates.update(cx, |u, cx| u.set(&id, found, cx));
                    }
                    Err(e) => this.error = Some(e.into()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.saving || self.stale(cx) || self.conflict() {
            return;
        }
        let client = self.client.clone();
        let id = self.conversation_id.clone();
        let preview = &self.shown.preview;
        let params = json!({
            "conversationId": id,
            "action": "reapply",
            "targetProfile": preview["targetProfile"],
            "expectedRevision": preview["expectedRevision"],
            "expectedDigest": preview["expectedDigest"],
        });
        self.saving = true;
        self.error = None;
        cx.spawn_in(window, async move |this, cx| {
            let result = client
                .request_json::<ConversationSetAgentProfile>(params)
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.saving = false;
                match result {
                    Ok(result) if result["status"] == "applied" => {
                        this.updates.update(cx, |u, cx| u.set(&id, None, cx));
                        ModalLayer::close(window, cx);
                    }
                    Ok(result) => {
                        // Show the daemon's new preview; the user decides again.
                        if result["preview"].is_object() {
                            this.shown.preview = result["preview"].clone();
                            let shown = this.shown.clone();
                            this.updates.update(cx, |u, cx| u.set(&id, Some(shown), cx));
                        } else {
                            this.updates.update(cx, |u, cx| u.set(&id, None, cx));
                        }
                        this.error = Some(
                            "Profile or configuration changed. Review the refreshed preview and confirm again. Nothing was applied."
                                .into(),
                        );
                    }
                    Err(e) => this.error = Some(e.to_string().into()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl Focusable for ProfileReviewDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn field(label: &str, value: String, cx: &App) -> impl IntoElement + use<> {
    v_flex()
        .w_full()
        .min_w_0()
        .child(
            div()
                .text_role(TextRole::Caption)
                .text_color(cx.theme().colors.text.muted)
                .child(SharedString::from(label.to_string())),
        )
        .child(div().w_full().child(SharedString::from(value)))
}

fn text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        other => change_value(other),
    }
}

impl Render for ProfileReviewDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let stale = self.stale(cx);
        let conflict = self.conflict();
        let gone = self.updates.read(cx).get(&self.conversation_id).is_none();
        let error = self.error.clone().or_else(|| {
            stale.then(|| SharedString::from(if gone { UNAVAILABLE } else { CHANGED }))
        });
        let preview = &self.shown.preview;
        let changed: Vec<&Value> = preview["changedFields"]
            .as_array()
            .into_iter()
            .flatten()
            .collect();
        let requirements: Vec<&Value> = preview["unchangedRequirements"]
            .as_array()
            .into_iter()
            .flatten()
            .collect();
        let mut body = v_flex().w_full().gap_3();
        if let Some(error) = &error {
            body = body.child(
                Callout::new("profile-error", Tone::Destructive, "Not ready to apply")
                    .text(error.clone()),
            );
        }
        if conflict {
            body = body.child(
                Callout::new("profile-conflict", Tone::Destructive, "Cannot be applied")
                    .text(CONFLICT),
            );
        }
        for row in &changed {
            let pointer = row["pointer"].as_str().unwrap_or_default();
            let profile = (self.shown.profile.as_str(), self.shown.label());
            body = body.child(field(
                &field_name(pointer),
                change_summary(&with_rule_set_names(row, &self.rule_sets), profile),
                cx,
            ));
        }
        if changed.is_empty() {
            body = body.child(Label::new(
                "No effective setting or instruction changed. The definition's metadata or shadowed recommendations changed; your own choices stay.",
            )
            .color(TextColor::Muted));
        }
        if !requirements.is_empty() {
            let label = format!("Unchanged requirements ({})", requirements.len());
            body = body.child(disclosure(
                Button::new("profile-requirements", label)
                    .icon(chevron(self.requirements_open))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.requirements_open = !this.requirements_open;
                        cx.notify();
                    })),
            ));
            if self.requirements_open {
                for row in &requirements {
                    let pointer = row["pointer"].as_str().unwrap_or_default();
                    let row = with_rule_set_names(row, &self.rule_sets);
                    body = body.child(field(&field_name(pointer), change_value(&row["value"]), cx));
                }
            }
        }
        body = body.child(disclosure(
            Button::new("profile-definition", "Target definition details")
                .icon(chevron(self.definition_open))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.definition_open = !this.definition_open;
                    cx.notify();
                })),
        ));
        if self.definition_open {
            let definition = &self.shown.preview["targetDefinition"];
            let instructions = definition["instructions"].as_str().unwrap_or_default();
            body = body
                .child(field("Label", self.shown.label().to_string(), cx))
                .child(field("When to use", text(&definition["whenToUse"]), cx))
                .child(field("Usable by", text(&definition["usableBy"]), cx))
                .child(field(
                    "Instructions",
                    change_value(&instructions.into()),
                    cx,
                ));
        }
        let mut dialog = DialogShell::new(
            "profile-review",
            &self.focus,
            format!("Apply updated {} profile", self.shown.label()),
        )
        .size(DialogSize::Medium)
        .description("Only changed fields are shown. Your conversation choices are preserved.")
        .child(body.items_start());
        if error.is_some() || conflict {
            dialog = dialog.footer(
                Button::new("profile-again", "Review again")
                    .style(ButtonStyle::Outlined)
                    .disabled(self.saving)
                    .on_click(cx.listener(|this, _, _, cx| this.review_again(cx))),
            );
        }
        dialog
            .footer(
                Button::new("profile-cancel", "Cancel")
                    .style(ButtonStyle::Outlined)
                    .on_click(|_, window, cx| ModalLayer::close(window, cx)),
            )
            .footer(
                Button::new(
                    "profile-apply",
                    if self.saving {
                        "Applying…"
                    } else {
                        "Apply updated profile"
                    },
                )
                .style(ButtonStyle::Solid)
                .disabled(self.saving || stale || conflict)
                .on_click(cx.listener(|this, _, window, cx| this.apply(window, cx))),
            )
    }
}

/// A section toggle whose chevron lines up with the fields above it.
fn disclosure(toggle: Button) -> impl IntoElement {
    div().ml(rems(-0.5)).child(toggle.size(ControlSize::Small))
}

fn chevron(open: bool) -> IconName {
    if open {
        IconName::ChevronDown
    } else {
        IconName::ChevronRight
    }
}
