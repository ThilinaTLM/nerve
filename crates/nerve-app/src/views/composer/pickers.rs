//! The toolbar pickers: agent profile, model with reasoning level,
//! permission rule set, skills and sub-agents. Their contents come from
//! [`ComposerState`] for the current target; changes go back through it.

use gpui::{
    AnyElement, AppContext, Context, Entity, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Subscription, WeakEntity,
    Window, div, prelude::FluentBuilder, rems,
};
use nerve_client::contracts::PermissionDecision;
use nerve_ui::prelude::*;

use super::{Composer, Panel};
use crate::actions::{CycleModel, CyclePermissions, CycleProfile};
use crate::composer::settings::{ModelRef, ThinkingLevel, escape, skill_group_names, skill_kind};
use crate::composer::state::{AgentView, ComposerState, Target};
use crate::views::model_picker::{
    model_name, model_of, model_sections, reasoning_footer, short_model_name,
};

pub(super) struct Pickers {
    profile: Entity<Picker>,
    model: Entity<Picker>,
    permission: Entity<Picker>,
    skills: Entity<Picker>,
    agents: Entity<Picker>,
    /// The first row of the settings panel, focused when that opens.
    settings: FocusHandle,
}

impl Pickers {
    pub(super) fn new(
        composer: WeakEntity<Composer>,
        window: &mut Window,
        cx: &mut Context<Composer>,
    ) -> Self {
        let footer_composer = composer.clone();
        Self {
            settings: cx.focus_handle().tab_stop(true),
            profile: cx.new(|cx| {
                Picker::new("profile-picker", PickerMode::Single, window, cx)
                    .radio()
                    .title("Agent profile")
                    .searchable("Search profiles", window, cx)
                    .width(rems(24.))
                    .empty_text("No agent profiles")
            }),
            model: cx.new(|cx| {
                Picker::new("model-picker", PickerMode::Single, window, cx)
                    .dismiss_on_confirm(false)
                    .title("Model")
                    .show_count(true)
                    .searchable("Search models", window, cx)
                    .width(rems(20.))
                    .max_list_height(rems(20.))
                    .empty_text("No models are configured")
                    .footer(move |_, cx| composer_reasoning(&footer_composer, cx))
            }),
            permission: cx.new(|cx| {
                let composer = composer.clone();
                Picker::new("permission-picker", PickerMode::Single, window, cx)
                    .radio()
                    .title("Permissions")
                    .searchable("Search permissions", window, cx)
                    .width(rems(24.))
                    .header_actions(move |_, _| {
                        let composer = composer.clone();
                        IconButton::new("permission-refresh", IconName::RefreshCw, "Refresh")
                            .on_click(move |_, _, cx| {
                                let _ = composer.update(cx, |this, cx| {
                                    this.state.update(cx, |s, cx| s.reload_rule_sets(cx))
                                });
                            })
                            .into_any_element()
                    })
            }),
            skills: cx.new(|cx| {
                Picker::new("skills-picker", PickerMode::Multi, window, cx)
                    .title("Skills")
                    .header_actions(reset_action(composer.clone(), &["/skills"]))
                    .searchable("Search skills", window, cx)
                    .width(rems(20.))
                    .empty_text("No skills are available for this project.")
            }),
            agents: cx.new(|cx| {
                Picker::new("agents-picker", PickerMode::Multi, window, cx)
                    .title("Sub-agents")
                    .header_actions(reset_action(
                        composer.clone(),
                        &["/subagents", "/tools/subagents"],
                    ))
                    .searchable("Search sub-agents", window, cx)
                    .width(rems(20.))
                    .empty_text("No sub-agent profiles are available.")
            }),
        }
    }

    pub(super) fn subscribe(
        &self,
        window: &mut Window,
        cx: &mut Context<Composer>,
    ) -> Vec<Subscription> {
        [
            (Panel::Profile, &self.profile),
            (Panel::Model, &self.model),
            (Panel::Permission, &self.permission),
            (Panel::Skills, &self.skills),
            (Panel::Agents, &self.agents),
        ]
        .into_iter()
        .map(|(panel, picker)| {
            cx.subscribe_in(picker, window, move |this, _, event, window, cx| {
                this.on_picker_event(panel, event, window, cx)
            })
        })
        .collect()
    }

    fn get(&self, panel: Panel) -> Option<&Entity<Picker>> {
        Some(match panel {
            Panel::Profile => &self.profile,
            Panel::Model => &self.model,
            Panel::Permission => &self.permission,
            Panel::Skills => &self.skills,
            Panel::Agents => &self.agents,
            _ => return None,
        })
    }
}

/// "Reset to defaults" for the overrides under `prefixes`.
fn reset_action(
    composer: WeakEntity<Composer>,
    prefixes: &'static [&'static str],
) -> impl Fn(&mut Window, &mut gpui::App) -> AnyElement + 'static {
    move |_, cx| {
        let composer = composer.clone();
        let overridden = composer
            .upgrade()
            .and_then(|this| {
                let this = this.read(cx);
                let view = this.state.read(cx).view(this.target.as_ref()?)?.clone();
                Some(prefixes.iter().any(|p| view.overrides.pointer(p).is_some()))
            })
            .unwrap_or(false);
        if !overridden {
            return div().into_any_element();
        }
        IconButton::new("picker-reset", IconName::RotateCcw, "Reset to defaults")
            .on_click(move |_, _, cx| {
                let _ = composer.update(cx, |this, cx| {
                    let Some(target) = this.target.clone() else {
                        return;
                    };
                    this.state.update(cx, |s, cx| {
                        for prefix in prefixes {
                            s.reset(&target, prefix, cx);
                        }
                    });
                });
            })
            .into_any_element()
    }
}

/// The reasoning-level control under the model list, for the selected model.
fn composer_reasoning(composer: &WeakEntity<Composer>, cx: &mut gpui::App) -> AnyElement {
    let Some(this) = composer.upgrade() else {
        return div().into_any_element();
    };
    let (target, view, levels, model_label) = {
        let this = this.read(cx);
        let state = this.state.read(cx);
        let Some(target) = this.target.clone() else {
            return div().into_any_element();
        };
        let Some(view) = state.view(&target).cloned() else {
            return div().into_any_element();
        };
        let model = view.resolution.model();
        let levels = model
            .as_ref()
            .map(|m| state.supported_levels(m))
            .unwrap_or_default();
        let model_label = model
            .as_ref()
            .map(|m| {
                state
                    .model_info(m)
                    .map(model_name)
                    .unwrap_or_else(|| m.model_id.clone())
            })
            .unwrap_or_default();
        (target, view, levels, model_label)
    };
    if levels.len() <= 1 {
        return div().into_any_element();
    }
    let weak = composer.clone();
    reasoning_footer(
        &levels,
        view.resolution.reasoning(),
        &model_label,
        view.resolution.locked_by("/reasoningLevel").as_deref(),
        move |level, _, cx| {
            let target = target.clone();
            let _ = weak.update(cx, |this, cx| {
                this.state
                    .update(cx, |s, cx| s.set_reasoning(&target, level, cx))
            });
        },
    )
    .into_any_element()
}

/// The web composer's glyphs (`composer-icons.ts`).
pub(super) fn profile_icon(name: &str) -> IconName {
    match name {
        "planning" => IconName::ClipboardList,
        "coding" => IconName::Code2,
        "lead" => IconName::Network,
        _ => IconName::Bot,
    }
}

pub(super) fn permission_icon(id: &str) -> IconName {
    match id {
        "read_only" => IconName::ShieldMinus,
        "autonomous" => IconName::ShieldZap,
        "supervised" => IconName::ShieldCheck,
        "planning" => IconName::ShieldEllipsis,
        _ => IconName::ShieldCog,
    }
}

/// Profile groups (`composer-profile-items.ts`).
fn profile_group(source: &str) -> &'static str {
    match source {
        "builtin" => "Built-in",
        "user" => "Personal",
        "project" => "Project",
        _ => "Profiles",
    }
}

/// Skill groups in the order of the Skills page, with their icons.
fn skill_group(source: &str) -> (usize, &'static str, IconName) {
    match source {
        "project" => (0, "Project", IconName::Folder),
        "user" => (1, "User", IconName::User),
        "nerve" => (2, "Nerve", IconName::SkillNerve),
        "agentBrowser" => (3, "Agent Browser", IconName::SkillAgentBrowser),
        "browserValet" => (4, "Browser Valet", IconName::SkillBrowserValet),
        _ => (5, "Other", IconName::Folder),
    }
}

/// Groups `(group, item)` pairs into sections, keeping first-seen group order.
fn sections(items: Vec<(&'static str, PickerItem)>) -> Vec<PickerSection> {
    let mut out: Vec<(&'static str, Vec<PickerItem>)> = Vec::new();
    for (group, item) in items {
        match out.iter_mut().find(|(g, _)| *g == group) {
            Some((_, list)) => list.push(item),
            None => out.push((group, vec![item])),
        }
    }
    out.into_iter()
        .map(|(group, items)| PickerSection::new(Some(group), items))
        .collect()
}

/// A composer setting a shortcut steps through.
#[derive(Clone, Copy, Debug)]
pub enum CycleValue {
    Profile,
    Model,
    Permissions,
    Reasoning,
}

/// The value after the current one, wrapping (the first when none is
/// current); `None` when there is no other to go to.
fn next_after<T: Clone>(values: &[T], current: impl Fn(&T) -> bool) -> Option<T> {
    let next = values
        .iter()
        .position(&current)
        .map_or(0, |at| (at + 1) % values.len());
    values.get(next).filter(|v| !current(v)).cloned()
}

impl Panel {
    /// Whether the compact toolbar opens it from its settings panel.
    pub(super) fn in_settings(self) -> bool {
        matches!(
            self,
            Panel::Profile | Panel::Permission | Panel::Skills | Panel::Agents
        )
    }
}

/// A picker of the toolbar: its own button, or a row of the settings panel.
struct Control {
    panel: Panel,
    id: &'static str,
    name: &'static str,
    icon: IconName,
    /// The current choice, or how many are on.
    value: String,
    /// Changed for this conversation.
    changed: bool,
    key: Option<SharedString>,
}

impl Control {
    fn trigger(&self) -> PickerTrigger {
        if matches!(self.panel, Panel::Skills | Panel::Agents) {
            let name = SharedString::from(format!("{} ({})", self.name, self.value));
            return PickerTrigger::new(self.id, name)
                .icon(self.icon)
                .dot(self.changed);
        }
        PickerTrigger::new(self.id, self.name)
            .icon(self.icon)
            .label(self.value.clone())
            .tooltip(self.name, self.key.clone())
    }
}

impl Composer {
    fn agent_view(&self, cx: &gpui::App) -> Option<AgentView> {
        self.state.read(cx).view(self.target.as_ref()?).cloned()
    }

    /// Fills a picker before it opens and while it is open.
    pub(super) fn open_picker(
        &mut self,
        panel: Panel,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(picker) = self.pickers.get(panel).cloned() else {
            return;
        };
        self.fill_picker(panel, cx);
        let back = self.compact && panel.in_settings();
        picker.update(cx, |p, cx| {
            p.set_back(back, cx);
            p.reset(cx);
        });
        picker.update(cx, |p, cx| p.focus(window, cx));
    }

    /// The compact toolbar's settings list, also as the way back from one of
    /// its pickers.
    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panel = Some(Panel::Settings);
        window.focus(&self.pickers.settings, cx);
        cx.notify();
    }

    pub(super) fn refresh_open_picker(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = self.panel {
            self.fill_picker(panel, cx);
        }
    }

    fn fill_picker(&mut self, panel: Panel, cx: &mut Context<Self>) {
        let Some(picker) = self.pickers.get(panel).cloned() else {
            return;
        };
        let (list, switch) = self.picker_rows(panel, cx);
        picker.update(cx, |p, cx| {
            p.set_sections(list, cx);
            p.set_switch(switch, cx);
        });
    }

    /// What a picker lists, and its switch.
    fn picker_rows(
        &self,
        panel: Panel,
        cx: &gpui::App,
    ) -> (Vec<PickerSection>, Option<PickerSwitch>) {
        let project = self.project_id(cx).unwrap_or_default();
        let view = self.agent_view(cx).unwrap_or_default();
        let state = self.state.read(cx);
        let mut switch = None;
        let list = match panel {
            Panel::Profile => {
                let profiles = state.profiles(&project);
                let items: Vec<_> = profiles
                    .iter()
                    .filter(|p| {
                        p.usable_by_lead && p.applicable && (p.error.is_none() || p.needs_review)
                    })
                    // A sub-agent's profile is shown, not changed, here.
                    .filter(|p| !view.child || view.profile.as_deref() == Some(p.name.as_str()))
                    .map(|p| {
                        let mut item = PickerItem::new(p.name.clone(), p.label.clone())
                            .checked(view.profile.as_deref() == Some(p.name.as_str()));
                        if p.needs_review {
                            item = item
                                .detail("Waiting for your review")
                                .disabled(Some("Review it in Settings → Agent profiles"));
                        } else if let Some(when) = &p.when_to_use {
                            item = item.detail(when.clone());
                        }
                        (profile_group(&p.source), item)
                    })
                    .collect();
                sections(items)
            }
            Panel::Model => model_sections(
                &state.models(Some(&project)),
                view.resolution.model().as_ref(),
                view.resolution.locked_by("/model").as_deref(),
            ),
            Panel::Permission => {
                let current = view.resolution.permission();
                let locked = view.resolution.locked_by("/permissionRuleSetId");
                let items = state
                    .rule_sets
                    .iter()
                    .filter(|r| r.id != "baseline" && r.enabled)
                    // Nobody answers a sub-agent, so it gets no rule set that asks.
                    .filter(|r| {
                        !view.child
                            || !r.rules.iter().any(|rule| {
                                rule.enabled && rule.decision == PermissionDecision::Prompt
                            })
                    })
                    .map(|r| {
                        let group = if r.source.to_string() == "builtin" {
                            "Built-in"
                        } else {
                            "Custom"
                        };
                        let mut item = PickerItem::new(r.id.clone(), r.name.clone())
                            .checked(r.id == current)
                            .disabled(locked.as_ref().map(|p| format!("Locked by {p}")));
                        if let Some(description) = &r.description {
                            item = item.detail(description.clone());
                        }
                        (group, item)
                    })
                    .collect();
                sections(items)
            }
            Panel::Skills => {
                let mut skills: Vec<_> = state.skills(&project).iter().collect();
                skills.sort_by_key(|s| skill_group(&s.source.to_string()).0);
                let mut groups: Vec<PickerSection> = Vec::new();
                for (source, item) in skills.into_iter().map(|skill| {
                    let source = skill.source.to_string();
                    let kind = skill_kind(&source);
                    let pointer = format!("/skills/{}/{}", escape(kind), escape(&skill.name));
                    let item = PickerItem::new(skill.name.clone(), skill.name.clone())
                        .keyword(skill.description.clone())
                        .tooltip(format!("{}\n{}", skill.name, skill.description.trim()))
                        .checked(view.resolution.skill_enabled(kind, &skill.name))
                        .disabled(
                            view.resolution
                                .locked_by(&pointer)
                                .map(|p| format!("Required by {p}")),
                        );
                    (source, item)
                }) {
                    let (_, title, icon) = skill_group(&source);
                    match groups.last_mut() {
                        Some(group) if group.title.as_deref() == Some(title) => {
                            group.items.push(item)
                        }
                        _ => groups.push(
                            PickerSection::new(Some(title), vec![item])
                                .icon(icon)
                                .group_names(skill_group_names(&source)),
                        ),
                    }
                }
                groups
            }
            Panel::Agents => {
                let delegation = view.resolution.delegation();
                if let Some(on) = delegation
                    && !view.child
                {
                    switch = Some(PickerSwitch {
                        label: "Delegation".into(),
                        description: None,
                        on,
                    });
                }
                let items = state
                    .profiles(&project)
                    .iter()
                    .filter(|p| p.usable_by_subagent)
                    .map(|p| {
                        let pointer = format!("/subagents/{}/enabled", escape(&p.name));
                        let reason = if view.child {
                            Some("Configure sub-agents in the lead conversation".to_string())
                        } else {
                            p.error.clone().or_else(|| {
                                view.resolution
                                    .locked_by(&pointer)
                                    .map(|by| format!("Required by {by}"))
                            })
                        };
                        let item = PickerItem::new(p.name.clone(), p.label.clone())
                            .checked(view.resolution.subagent_enabled(&p.name, p.default_enabled))
                            .disabled(reason);
                        ("Sub-agents", item)
                    })
                    .collect();
                sections(items)
            }
            _ => Vec::new(),
        };
        (list, switch)
    }

    /// Selects the next value after the current one, as picking it would.
    /// False when there is nothing to change: the pickers are off, the value
    /// is locked by the profile or there is one choice.
    pub fn cycle(&mut self, value: CycleValue, cx: &mut Context<Self>) -> bool {
        let (Some(target), Some(view)) = (self.target.clone(), self.agent_view(cx)) else {
            return false;
        };
        if !self.can_edit(cx) {
            return false;
        }
        let panel = match value {
            CycleValue::Profile => Panel::Profile,
            CycleValue::Model => Panel::Model,
            CycleValue::Permissions => Panel::Permission,
            CycleValue::Reasoning => {
                let r = &view.resolution;
                let levels = r
                    .model()
                    .map(|m| self.state.read(cx).supported_levels(&m))
                    .unwrap_or_default();
                if r.locked_by("/reasoningLevel").is_some() {
                    return false;
                }
                let Some(level) = next_after(&levels, |l| *l == r.reasoning()) else {
                    return false;
                };
                self.state
                    .update(cx, |s, cx| s.set_reasoning(&target, level, cx));
                return true;
            }
        };
        let mut choices: Vec<(SharedString, bool)> = Vec::new();
        for item in self.picker_rows(panel, cx).0.iter().flat_map(|s| &s.items) {
            if !item.disabled && !choices.iter().any(|(id, _)| *id == item.id) {
                choices.push((item.id.clone(), item.checked));
            }
        }
        let Some((id, _)) = next_after(&choices, |(_, checked)| *checked) else {
            return false;
        };
        self.confirm(panel, &target, &id, cx);
        true
    }

    fn on_picker_event(
        &mut self,
        panel: Panel,
        event: &PickerEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.target.clone() else {
            return;
        };
        match event {
            // On a phone the sheet slides away first.
            PickerEvent::Dismiss if nerve_ui::phone::sheets() > 0 => {
                let this = cx.weak_entity();
                window.defer(cx, move |window, cx| {
                    let close = move |window: &mut Window, cx: &mut gpui::App| {
                        let _ = this.update(cx, |this, cx| this.close_panel(window, cx));
                    };
                    nerve_ui::phone::leave_sheet(close, window, cx);
                });
            }
            PickerEvent::Dismiss => self.close_panel(window, cx),
            PickerEvent::Back => self.open_settings(window, cx),
            PickerEvent::Confirm(id) => self.confirm(panel, &target, id, cx),
            PickerEvent::Toggle { id, checked } => {
                let project = self.project_id(cx).unwrap_or_default();
                self.state.update(cx, |s, cx| match panel {
                    Panel::Skills => {
                        if let Some(skill) = s
                            .skills(&project)
                            .iter()
                            .find(|k| k.name == id.as_ref())
                            .cloned()
                        {
                            s.set_skill(&target, &skill, *checked, cx);
                        }
                    }
                    Panel::Agents => s.set_subagent(&target, id, *checked, cx),
                    _ => {}
                });
            }
            PickerEvent::SwitchToggled(on) => {
                self.state
                    .update(cx, |s, cx| s.set_delegation(&target, *on, cx));
            }
            PickerEvent::QueryChanged(_) => {}
        }
    }

    fn confirm(
        &mut self,
        panel: Panel,
        target: &Target,
        id: &SharedString,
        cx: &mut Context<Self>,
    ) {
        self.state.update(cx, |s, cx| match panel {
            Panel::Profile => s.set_profile(target, id, cx),
            Panel::Model => {
                if let Some(model) = model_of(id) {
                    let level = s
                        .view(target)
                        .map(|v| v.resolution.reasoning())
                        .unwrap_or(ThinkingLevel::Off);
                    s.set_model(target, model, level, cx);
                }
            }
            Panel::Permission => s.set_permission(target, id, cx),
            _ => {}
        });
    }

    /// Profile, model, permission, skills and sub-agents triggers with their popovers.
    pub(super) fn render_pickers(
        &mut self,
        enabled: bool,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let project = self.project_id(cx).unwrap_or_default();
        let view = self.agent_view(cx);
        let state: &ComposerState = self.state.read(cx);
        let Some(view) = view else {
            return Vec::new();
        };
        let r = &view.resolution;

        let profile_name = view.profile.clone().unwrap_or_default();
        let profile_label = state
            .profiles(&project)
            .iter()
            .find(|p| p.name == profile_name)
            .map(|p| p.label.clone())
            .unwrap_or_else(|| profile_name.clone());

        let model = r.model();
        // A model the picker does not offer (its provider is not configured,
        // or it left the catalogue) is named by its key, as on the web.
        let usable = |m: &ModelRef| {
            state
                .models(Some(&project))
                .iter()
                .any(|i| i.provider == m.provider && i.model_id == m.model_id)
        };
        let (model_label, levels) = match &model {
            Some(m) if usable(m) => (
                state
                    .model_info(m)
                    .map(model_name)
                    .unwrap_or_else(|| m.model_id.clone()),
                state.supported_levels(m),
            ),
            Some(m) => (
                format!("{}:{} (unavailable)", m.provider, m.model_id),
                Vec::new(),
            ),
            None => ("Select model".to_string(), Vec::new()),
        };
        let model_label = if nerve_ui::phone::touch_sizes() {
            short_model_name(&model_label)
        } else {
            model_label
        };
        let level = r.reasoning();
        let suffix = (levels.len() > 1 && level != ThinkingLevel::Off)
            .then(|| format!("({})", level.short_label()));

        let permission = r.permission();
        let permission_label = state
            .rule_sets
            .iter()
            .find(|s| s.id == permission)
            .map(|s| s.name.clone())
            .unwrap_or_else(|| permission.clone());

        let skills = state.skills(&project);
        let enabled_skills = skills
            .iter()
            .filter(|s| r.skill_enabled(skill_kind(&s.source.to_string()), &s.name))
            .count();
        let skills_overridden = view.overrides.get("skills").is_some();
        let subagents: Vec<_> = state
            .profiles(&project)
            .iter()
            .filter(|p| p.usable_by_subagent)
            .collect();
        let available_subagents = subagents
            .iter()
            .filter(|p| p.error.is_none() && r.subagent_enabled(&p.name, p.default_enabled))
            .count();
        let agents_overridden = view.overrides.get("subagents").is_some()
            || view.overrides.pointer("/tools/subagents").is_some();
        let reasoning_conflict = r.has_diagnostic("unsupported-reasoning");
        let total_subagents = subagents.len();
        let total_skills = skills.len();

        let mut out = Vec::new();
        let popover = |this: &mut Self,
                       panel: Panel,
                       trigger: PickerTrigger,
                       cx: &mut Context<Self>| {
            let open = this.panel == Some(panel);
            let picker = this.pickers.get(panel).cloned();
            // The ones with a label truncate it before anything is cut off.
            let labelled = !matches!(panel, Panel::Skills | Panel::Agents);
            let trigger = trigger.when(labelled, PickerTrigger::shrink);
            Popover::new(
                SharedString::from(format!("{panel:?}-popover")),
                trigger.open(open).disabled(!enabled).on_click(
                    cx.listener(move |this, _, window, cx| this.toggle_panel(panel, window, cx)),
                ),
            )
            .placement(PopoverPlacement::AboveStart)
            .arrow(true)
            .when(labelled, Popover::shrink)
            .when(open, |p| p.when_some(picker, |p, picker| p.content(picker)))
            .on_dismiss(this.dismiss_handler(cx))
            .into_any_element()
        };
        let hint = |action: &dyn gpui::Action, cx: &gpui::App| crate::actions::hint(action, cx);
        let model_key = hint(&CycleModel, cx);
        let profile = (!profile_name.is_empty()).then(|| Control {
            panel: Panel::Profile,
            id: "composer-profile",
            name: "Agent profile",
            icon: profile_icon(&profile_name),
            value: profile_label,
            changed: false,
            key: hint(&CycleProfile, cx),
        });
        let mut rest = vec![
            Control {
                panel: Panel::Permission,
                id: "composer-permission",
                name: "Permissions",
                icon: permission_icon(&permission),
                value: permission_label,
                changed: view.overrides.get("permissionRuleSetId").is_some(),
                key: hint(&CyclePermissions, cx),
            },
            Control {
                panel: Panel::Skills,
                id: "composer-skills",
                name: "Skills",
                icon: IconName::BookOpen,
                value: format!("{enabled_skills}/{total_skills}"),
                changed: skills_overridden,
                key: None,
            },
        ];
        if total_subagents > 0 {
            rest.push(Control {
                panel: Panel::Agents,
                id: "composer-agents",
                name: "Sub-agents",
                icon: IconName::Users,
                value: format!("{available_subagents}/{total_subagents}"),
                changed: agents_overridden,
                key: None,
            });
        }
        let compact = self.compact;
        if !compact && let Some(profile) = &profile {
            out.push(popover(self, Panel::Profile, profile.trigger(), cx));
        }
        let model_icon = model
            .as_ref()
            .map(|m| provider_icon(&m.provider, &m.model_id))
            .unwrap_or(IconName::Boxes);
        let mut model_trigger = PickerTrigger::new("composer-model", "Model")
            .icon(model_icon)
            .label(model_label)
            .tooltip("Model", model_key);
        if let Some(suffix) = suffix {
            model_trigger = model_trigger.suffix(suffix);
        }
        out.push(popover(self, Panel::Model, model_trigger, cx));
        if reasoning_conflict {
            out.push(
                Badge::new("Reasoning conflict")
                    .tone(Tone::Destructive)
                    .into_any_element(),
            );
        }
        if compact {
            let controls: Vec<Control> = profile.into_iter().chain(rest).collect();
            out.push(self.render_settings(controls, enabled, cx));
        } else {
            for control in &rest {
                out.push(popover(self, control.panel, control.trigger(), cx));
            }
        }
        out
    }

    /// The compact toolbar's settings button. Its popover lists `controls`
    /// and shows the picker of the one that was chosen.
    fn render_settings(
        &mut self,
        controls: Vec<Control>,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let changed = controls.iter().any(|c| c.changed);
        let open = self
            .panel
            .filter(|p| *p == Panel::Settings || p.in_settings());
        let content = open.map(|panel| match self.pickers.get(panel) {
            Some(picker) => picker.clone().into_any_element(),
            None => self.render_settings_list(&controls, cx),
        });
        let trigger = PickerTrigger::new("composer-settings", "Conversation settings")
            .icon(IconName::SlidersHorizontal)
            .dot(changed)
            .open(open.is_some())
            .disabled(!enabled)
            .on_click(cx.listener(|this, _, window, cx| {
                let open = this
                    .panel
                    .is_some_and(|p| p == Panel::Settings || p.in_settings());
                if open {
                    this.close_panel(window, cx);
                } else {
                    this.open_settings(window, cx);
                }
            }));
        Popover::new("composer-settings-popover", trigger)
            .placement(PopoverPlacement::AboveStart)
            .arrow(true)
            .list_navigation()
            .when_some(content, |p, content| p.content(content))
            .on_dismiss(self.dismiss_handler(cx))
            .into_any_element()
    }

    fn render_settings_list(&self, controls: &[Control], cx: &mut Context<Self>) -> AnyElement {
        let rows = controls.iter().enumerate().map(|(ix, control)| {
            let panel = control.panel;
            let mut name = format!("{}: {}", control.name, control.value);
            if control.changed {
                name.push_str(", changed for this conversation");
            }
            ButtonLike::new(
                SharedString::from(format!("{}-row", control.id)),
                SharedString::from(name),
            )
            .role(gpui::Role::MenuItem)
            .when(ix == 0, |b| b.track_focus(&self.pickers.settings))
            .size(ControlSize::Large)
            .full_width()
            .on_click(cx.listener(move |this, _, window, cx| this.toggle_panel(panel, window, cx)))
            .child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .child(
                        Icon::new(control.icon)
                            .size(IconSize::Medium)
                            .color(TextColor::Muted),
                    )
                    .child(div().flex_none().child(control.name))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .justify_end()
                            .gap_1p5()
                            .when(control.changed, |el| el.child(StatusDot::new(Tone::Brand)))
                            .child(
                                Label::new(control.value.clone())
                                    .color(TextColor::Muted)
                                    .truncate(),
                            ),
                    )
                    .child(
                        Icon::new(IconName::ChevronRight)
                            .size(IconSize::Small)
                            .color(TextColor::Muted),
                    ),
            )
        });
        v_flex()
            .id("composer-settings-panel")
            .role(gpui::Role::Menu)
            .aria_label("Conversation settings")
            .w(nerve_ui::phone::panel_width(rems(20.)))
            .child(PanelHeader::new("Conversation settings").popover())
            .child(v_flex().px_2().pb_2().gap_0p5().children(rows))
            .into_any_element()
    }
}
