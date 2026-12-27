//! "Choose model & implement" (`PlanImplementationModelDialog.svelte`): the
//! model and reasoning level the accepted plan is implemented with. What the
//! target profile requires is fixed.

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement,
    Render, Subscription, Window, rems,
};
use nerve_client::contracts::ModelInfo;
use nerve_client::contracts::operations::ConversationPreviewAgentProfile;
use nerve_ui::prelude::*;
use serde_json::{Value, json};

use crate::composer::settings::{ModelRef, ThinkingLevel};
use crate::hub::DaemonAccess;
use crate::views::composer::active::{ModelChoices, model_choices};
use crate::views::model_picker::{model_name, model_of, model_sections, reasoning_footer};

/// The chosen model and reasoning level; `None` when nothing was changed.
pub(super) type Chosen = Option<(Value, ThinkingLevel)>;

/// What the target profile requires of the implementation.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Requirements {
    model: Option<ModelRef>,
    reasoning: Option<ThinkingLevel>,
}

impl Requirements {
    fn of(preview: &Value) -> Self {
        let requirements = &preview["requirements"];
        Self {
            model: ModelRef::from_json(&requirements["model"]),
            reasoning: requirements["reasoningLevel"]
                .as_str()
                .and_then(ThinkingLevel::from_key),
        }
    }

    fn allows(&self, model: &ModelInfo) -> bool {
        self.model
            .as_ref()
            .is_none_or(|m| m.provider == model.provider && m.model_id == model.model_id)
            && self
                .reasoning
                .is_none_or(|level| levels(model).contains(&level))
    }
}

fn levels(model: &ModelInfo) -> Vec<ThinkingLevel> {
    let levels: Vec<_> = model
        .supported_thinking_levels
        .iter()
        .filter_map(|l| ThinkingLevel::from_key(&l.to_string()))
        .collect();
    if levels.is_empty() {
        vec![ThinkingLevel::Off]
    } else {
        levels
    }
}

/// `level` if supported, else the next one up, else the highest below.
fn clamp(level: ThinkingLevel, supported: &[ThinkingLevel]) -> ThinkingLevel {
    supported
        .iter()
        .copied()
        .filter(|l| *l >= level)
        .min()
        .or_else(|| supported.iter().copied().max())
        .unwrap_or(ThinkingLevel::Off)
}

type Confirmed = Box<dyn Fn(Chosen, &mut App)>;

struct ImplementDialog {
    choices: ModelChoices,
    requirements: Requirements,
    selected: Option<ModelRef>,
    reasoning: ThinkingLevel,
    changed: bool,
    picker: Entity<Picker>,
    on_confirm: Confirmed,
    _picker: Subscription,
}

/// Asks for the model, then calls `on_confirm`. `target` is the pending
/// review's target profile.
pub(super) fn open(
    target: Value,
    on_confirm: impl Fn(Chosen, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(choices) = model_choices(cx) else {
        return;
    };
    let conversation_id = choices.conversation_id.clone();
    let dialog = cx.new(|cx: &mut Context<ImplementDialog>| {
        let weak = cx.weak_entity();
        let picker = cx.new(|cx| {
            Picker::new("implementation-model", PickerMode::Single, window, cx)
                .dismiss_on_confirm(false)
                .searchable("Search models", window, cx)
                .width(rems(28.))
                .max_list_height(rems(18.))
                .empty_text(
                    "No models available. Configure a provider or adjust Scoped Models in \
                     Settings.",
                )
                .footer(move |_, cx| {
                    weak.upgrade().map_or_else(
                        || gpui::div().into_any_element(),
                        |dialog| reasoning(&dialog, cx),
                    )
                })
        });
        let subscription =
            cx.subscribe_in(&picker, window, |this, _, event, window, cx| match event {
                PickerEvent::Confirm(id) => this.pick(id, cx),
                PickerEvent::Dismiss => ModalLayer::close(window, cx),
                _ => {}
            });
        let selected = choices.model.clone().or_else(|| {
            choices.models.first().map(|m| ModelRef {
                provider: m.provider.clone(),
                model_id: m.model_id.clone(),
            })
        });
        let reasoning = choices.reasoning;
        let mut dialog = ImplementDialog {
            choices,
            requirements: Requirements::default(),
            selected,
            reasoning,
            changed: false,
            picker,
            on_confirm: Box::new(on_confirm),
            _picker: subscription,
        };
        dialog.apply(cx);
        dialog
    });
    load_requirements(&dialog, conversation_id, target, cx);
    ModalLayer::open(dialog, ModalOptions::default(), window, cx);
}

/// The preview only narrows the choice: approval checks the profile again.
fn load_requirements(
    dialog: &Entity<ImplementDialog>,
    conversation_id: String,
    target: Value,
    cx: &mut App,
) {
    let Some(access) = cx.try_global::<DaemonAccess>().cloned() else {
        return;
    };
    let dialog = dialog.downgrade();
    cx.spawn(async move |cx| {
        let preview = access
            .client
            .request_json::<ConversationPreviewAgentProfile>(json!({
                "conversationId": conversation_id, "profile": target["name"]
            }))
            .await;
        let Ok(preview) = preview else { return };
        if preview["status"] != "ready"
            || preview["preview"]["targetProfile"]["digest"] != target["digest"]
        {
            return;
        }
        let _ = dialog.update(cx, |this, cx| {
            this.requirements = Requirements::of(&preview["preview"]);
            this.apply(cx);
        });
    })
    .detach();
}

impl ImplementDialog {
    fn info(&self) -> Option<&ModelInfo> {
        let selected = self.selected.as_ref()?;
        self.choices
            .models
            .iter()
            .find(|m| m.provider == selected.provider && m.model_id == selected.model_id)
    }

    fn pick(&mut self, id: &str, cx: &mut Context<Self>) {
        self.selected = model_of(id);
        self.changed = true;
        self.apply(cx);
    }

    /// Applies the requirements and the model's levels, then redraws the list.
    fn apply(&mut self, cx: &mut Context<Self>) {
        if let Some(required) = &self.requirements.model {
            self.selected = Some(required.clone());
        }
        let supported = self.info().map(levels).unwrap_or_default();
        self.reasoning = self
            .requirements
            .reasoning
            .unwrap_or_else(|| clamp(self.reasoning, &supported));
        let models: Vec<&ModelInfo> = self.choices.models.iter().collect();
        let allowed: Vec<bool> = models.iter().map(|m| self.requirements.allows(m)).collect();
        let usable: Vec<&ModelInfo> = models
            .into_iter()
            .zip(allowed)
            .filter_map(|(m, allowed)| allowed.then_some(m))
            .collect();
        let sections = model_sections(&usable, self.selected.as_ref(), None);
        self.picker
            .update(cx, |picker, cx| picker.set_sections(sections, cx));
        cx.notify();
    }

    fn confirm(&self, window: &mut Window, cx: &mut App) {
        let Some(info) = self.info().filter(|m| self.requirements.allows(m)) else {
            return;
        };
        let chosen = self.changed.then(|| {
            (
                json!({ "provider": info.provider, "modelId": info.model_id }),
                self.reasoning,
            )
        });
        ModalLayer::close(window, cx);
        (self.on_confirm)(chosen, cx);
    }
}

fn reasoning(dialog: &Entity<ImplementDialog>, cx: &mut App) -> gpui::AnyElement {
    let this = dialog.read(cx);
    let (levels, label) = this
        .info()
        .map(|m| (levels(m), model_name(m)))
        .unwrap_or_default();
    let current = this.reasoning;
    let locked = this
        .requirements
        .reasoning
        .map(|_| "the implementation profile");
    let weak = dialog.downgrade();
    reasoning_footer(&levels, current, &label, locked, move |level, _, cx| {
        let _ = weak.update(cx, |this, cx| {
            this.reasoning = level;
            this.changed = true;
            this.apply(cx);
        });
    })
}

impl Focusable for ImplementDialog {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.picker.focus_handle(cx)
    }
}

impl Render for ImplementDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let ready = self.info().is_some_and(|m| self.requirements.allows(m));
        let this = cx.entity().downgrade();
        let focus = self.picker.focus_handle(cx);
        DialogShell::new(
            "implementation-model-dialog",
            &focus,
            "Choose implementation model",
        )
        .size(DialogSize::Medium)
        .child(
            Label::new(
                "The selected model will be used when implementation continues in this \
                     conversation.",
            )
            .color(TextColor::Muted),
        )
        .child(self.picker.clone())
        .footer(
            Button::new("implementation-cancel", "Cancel")
                .style(ButtonStyle::Outlined)
                .on_click(|_, window, cx| ModalLayer::close(window, cx)),
        )
        .footer(
            Button::new("implementation-confirm", "Accept and implement")
                .style(ButtonStyle::Solid)
                .disabled(!ready)
                .on_click(move |_, window, cx| {
                    if let Some(dialog) = this.upgrade() {
                        let dialog = dialog.clone();
                        dialog.update(cx, |this, cx| this.confirm(window, cx));
                    }
                }),
        )
    }
}
