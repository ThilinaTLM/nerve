//! A form field that chooses a model and its reasoning level, with the picker of the
//! composer. No choice stands for Nerve's default model.

use gpui::{
    AppContext as _, ClickEvent, Context, Entity, EventEmitter, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder, rems,
};
use nerve_client::contracts::ModelInfo;
use nerve_ui::prelude::*;

use super::model_picker::{model_name, model_of, model_sections, reasoning_footer};
use crate::composer::settings::{ModelRef, ThinkingLevel};
use crate::composer::state::ComposerState;

/// The row that stands for no choice. Rows of models have a `/` in their id.
const DEFAULT: &str = "default";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelChoice {
    pub model: ModelRef,
    pub level: Option<ThinkingLevel>,
}

/// The user chose something else.
pub struct ModelChosen(pub Option<ModelChoice>);

pub struct ModelField {
    catalog: Entity<ComposerState>,
    project: String,
    name: SharedString,
    /// Offers only the project's scoped models, when it has any.
    scoped: bool,
    choice: Option<ModelChoice>,
    /// Built when it is first opened.
    picker: Option<(Entity<Picker>, Subscription)>,
    open: bool,
    /// The models last drawn: the catalog changes for many other reasons.
    offered: Vec<ModelRef>,
    _catalog: Subscription,
}

impl EventEmitter<ModelChosen> for ModelField {}

fn refs(models: &[&ModelInfo]) -> Vec<ModelRef> {
    let of = |m: &&ModelInfo| ModelRef {
        provider: m.provider.clone(),
        model_id: m.model_id.clone(),
    };
    models.iter().map(of).collect()
}

impl ModelField {
    pub fn new(
        catalog: Entity<ComposerState>,
        project: String,
        name: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> Self {
        catalog.update(cx, |catalog, cx| catalog.ensure_project(&project, cx));
        let changes = cx.observe(&catalog, |this, catalog, cx| {
            catalog.update(cx, |catalog, cx| catalog.ensure_project(&this.project, cx));
            let catalog = catalog.read(cx);
            let mut offered = refs(&catalog.models(None));
            offered.extend(refs(&catalog.models(Some(&this.project))));
            if this.offered != offered {
                this.offered = offered;
                this.fill(cx);
                cx.notify();
            }
        });
        Self {
            catalog,
            project,
            name: name.into(),
            scoped: true,
            choice: None,
            picker: None,
            open: false,
            offered: Vec::new(),
            _catalog: changes,
        }
    }

    pub fn set_scoped(&mut self, scoped: bool, cx: &mut Context<Self>) {
        if self.scoped != scoped {
            self.scoped = scoped;
            self.fill(cx);
        }
    }

    /// Shows `choice` without reporting it.
    pub fn set_choice(&mut self, choice: Option<ModelChoice>, cx: &mut Context<Self>) {
        if self.choice != choice {
            self.choice = choice;
            self.fill(cx);
            cx.notify();
        }
    }

    fn choose(&mut self, choice: Option<ModelChoice>, cx: &mut Context<Self>) {
        if self.choice != choice {
            self.set_choice(choice.clone(), cx);
            cx.emit(ModelChosen(choice));
        }
    }

    fn fill(&self, cx: &mut Context<Self>) {
        let Some((picker, _)) = &self.picker else {
            return;
        };
        let current = self.choice.as_ref().map(|choice| &choice.model);
        let project = self.scoped.then_some(self.project.as_str());
        let models = model_sections(&self.catalog.read(cx).models(project), current, None);
        let default = PickerItem::new(DEFAULT, "Default model")
            .icon(IconName::Sparkles)
            .checked(current.is_none());
        let mut sections = vec![PickerSection::new(None::<SharedString>, vec![default])];
        sections.extend(models);
        picker.update(cx, |picker, cx| picker.set_sections(sections, cx));
    }

    fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = !self.open;
        cx.notify();
        if !self.open {
            return;
        }
        if self.picker.is_none() {
            let field = cx.weak_entity();
            let picker = cx.new(|cx| {
                Picker::new("model-field-picker", PickerMode::Single, window, cx)
                    // The reasoning level is chosen after the model.
                    .dismiss_on_confirm(false)
                    .title("Model")
                    .searchable("Search models", window, cx)
                    .width(rems(20.))
                    .max_list_height(rems(20.))
                    .empty_text("No models found")
                    .footer(move |_, cx| {
                        let Some(this) = field.upgrade() else {
                            return div().into_any_element();
                        };
                        let this = this.read(cx);
                        let Some(choice) = this.choice.clone() else {
                            return div().into_any_element();
                        };
                        let levels = this.catalog.read(cx).supported_levels(&choice.model);
                        let level = choice.level.unwrap_or(ThinkingLevel::Off);
                        let name = this.model_text(&choice.model, cx);
                        let field = field.clone();
                        reasoning_footer(&levels, level, &name, None, move |level, _, cx| {
                            let choice = ModelChoice {
                                level: Some(level),
                                ..choice.clone()
                            };
                            let _ = field.update(cx, |this, cx| this.choose(Some(choice), cx));
                        })
                    })
            });
            let events = cx.subscribe(&picker, |this, _, event, cx| match event {
                PickerEvent::Dismiss => {
                    this.open = false;
                    cx.notify();
                }
                PickerEvent::Confirm(id) => {
                    let choice = model_of(id).map(|model| this.with_level(model, cx));
                    this.choose(choice, cx);
                }
                _ => {}
            });
            self.picker = Some((picker, events));
        }
        self.fill(cx);
        if let Some((picker, _)) = &self.picker {
            picker.update(cx, |picker, cx| {
                picker.reset(cx);
                picker.focus(window, cx);
            });
        }
    }

    /// Keeps the level chosen before, as far as `model` has it.
    fn with_level(&self, model: ModelRef, cx: &Context<Self>) -> ModelChoice {
        let levels = self.catalog.read(cx).supported_levels(&model);
        let level = self.choice.as_ref().and_then(|choice| choice.level);
        let level = level.unwrap_or(ThinkingLevel::Off).clamp_to(&levels);
        ModelChoice {
            model,
            level: (!levels.is_empty()).then_some(level),
        }
    }

    fn model_text(&self, model: &ModelRef, cx: &gpui::App) -> String {
        let info = self.catalog.read(cx).model_info(model);
        info.map_or_else(|| model.model_id.clone(), model_name)
    }

    fn text(&self, cx: &gpui::App) -> String {
        let Some(ModelChoice { model, level }) = &self.choice else {
            return "Default model".into();
        };
        let name = self.model_text(model, cx);
        let usable = refs(&self.catalog.read(cx).models(None));
        // Nothing is judged before the catalog is read.
        if !usable.is_empty() && !usable.contains(model) {
            return format!("{name} · Unavailable");
        }
        match level.filter(|level| *level != ThinkingLevel::Off) {
            Some(level) => format!("{name} · {}", level.label()),
            None => name,
        }
    }
}

impl Render for ModelField {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let text = self.text(cx);
        let trigger = ButtonLike::new("model-field", format!("{}: {text}", self.name))
            .style(ButtonStyle::Outlined)
            .full_width()
            .selected(self.open)
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.toggle(window, cx)))
            .child(div().flex_1().min_w_0().truncate().child(text))
            .child(Icon::new(IconName::ChevronDown).size(IconSize::Small));
        let field = cx.weak_entity();
        let picker = self.picker.as_ref().filter(|_| self.open);
        let popover = Popover::new("model-field-popover", div().w_full().child(trigger))
            .placement(PopoverPlacement::BelowStart)
            .when_some(picker, |popover, (picker, _)| {
                popover.content(picker.clone())
            })
            .on_dismiss(move |_, cx| {
                let _ = field.update(cx, |this, cx| {
                    this.open = false;
                    cx.notify();
                });
            });
        div().w_full().child(popover)
    }
}
