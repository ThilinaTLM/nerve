//! The toolbar pickers: agent profile, model with reasoning level,
//! permission rule set, skills and sub-agents. Their contents come from
//! [`ComposerState`] for the current target; changes go back through it.

use gpui::{
    AnyElement, AppContext, Context, Entity, IntoElement, ParentElement, SharedString, Styled,
    Subscription, WeakEntity, Window, div, prelude::FluentBuilder, rems,
};
use nerve_ui::prelude::*;

use super::{Composer, Panel};
use crate::composer::settings::{
    ModelRef, ThinkingLevel, escape, provider_display_name, skill_kind,
};
use crate::composer::state::{AgentView, ComposerState, Target};

pub(super) struct Pickers {
    profile: Entity<Picker>,
    model: Entity<Picker>,
    permission: Entity<Picker>,
    skills: Entity<Picker>,
    agents: Entity<Picker>,
}

impl Pickers {
    pub(super) fn new(
        composer: WeakEntity<Composer>,
        window: &mut Window,
        cx: &mut Context<Composer>,
    ) -> Self {
        let footer_composer = composer.clone();
        Self {
            profile: cx.new(|cx| {
                Picker::new("profile-picker", PickerMode::Single, window, cx)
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
                    .footer(move |_, cx| reasoning_footer(&footer_composer, cx))
            }),
            permission: cx.new(|cx| {
                let composer = composer.clone();
                Picker::new("permission-picker", PickerMode::Single, window, cx)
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
fn reasoning_footer(composer: &WeakEntity<Composer>, cx: &mut gpui::App) -> AnyElement {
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
    let locked = view.resolution.locked_by("/reasoningLevel");
    let current = view.resolution.reasoning();
    let weak = composer.clone();
    v_flex()
        .gap_1()
        .px_0p5()
        .pb_0p5()
        .child(
            h_flex()
                .gap_1()
                .px_1p5()
                .when(locked.is_some(), |el| {
                    el.child(Icon::new(IconName::Lock).size(IconSize::XSmall))
                })
                .child(
                    Label::new(match &locked {
                        Some(profile) => format!("Reasoning · {model_label} · locked by {profile}"),
                        None => format!("Reasoning · {model_label}"),
                    })
                    .color(TextColor::Muted)
                    .truncate(),
                ),
        )
        .child(
            SegmentedControl::new("reasoning-level", "Reasoning level")
                .chips()
                .size(ControlSize::Small)
                .options(levels.iter().map(|level| {
                    SegmentOption::new(level.key(), level.label()).disabled(locked.is_some())
                }))
                .selected(Some(current.key()))
                .on_select(move |id, _, cx| {
                    let Some(level) = ThinkingLevel::from_key(id) else {
                        return;
                    };
                    let target = target.clone();
                    let _ = weak.update(cx, |this, cx| {
                        this.state
                            .update(cx, |s, cx| s.set_reasoning(&target, level, cx))
                    });
                }),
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

/// A model's display name: the provider is the section title, so `label`
/// (which repeats it) is the fallback.
fn model_name(m: &nerve_client::contracts::ModelInfo) -> String {
    if m.name.is_empty() {
        m.label.clone()
    } else {
        m.name.clone()
    }
}

/// A context window as the web shows it: `1M`, `200K`.
pub(super) fn compact_tokens(tokens: u64) -> String {
    let (value, unit) = match tokens {
        t if t >= 1_000_000 => (t as f64 / 1_000_000.0, "M"),
        t if t >= 1_000 => (t as f64 / 1_000.0, "K"),
        t => return t.to_string(),
    };
    let text = format!("{value:.1}");
    format!("{}{unit}", text.trim_end_matches(".0"))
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

/// Skill groups in the web's order (`sortBySkillSource`), with their icons.
fn skill_group(source: &str) -> (usize, &'static str, IconName) {
    match source {
        "project" => (0, "Project", IconName::Folder),
        "user" => (1, "User", IconName::User),
        "agentBrowser" => (2, "Agent Browser", IconName::SkillAgentBrowser),
        "browserValet" => (3, "Browser Valet", IconName::SkillBrowserValet),
        "nerve" | "builtin" => (4, "Nerve", IconName::SkillNerve),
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
        picker.update(cx, |p, cx| p.reset(cx));
        picker.update(cx, |p, cx| p.focus(window, cx));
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
                            .icon(profile_icon(&p.name))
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
            Panel::Model => {
                let current = view.resolution.model();
                let locked = view.resolution.locked_by("/model");
                let mut providers: Vec<(String, Vec<PickerItem>)> = Vec::new();
                for m in state.models(Some(&project)) {
                    let key = format!("{}/{}", m.provider, m.model_id);
                    let checked = current
                        .as_ref()
                        .is_some_and(|c| c.provider == m.provider && c.model_id == m.model_id);
                    let images = m.input.iter().any(|i| i.to_string() == "image");
                    let item = PickerItem::new(key, model_name(m))
                        .icon(provider_icon(&m.provider, &m.model_id))
                        .keyword(m.model_id.clone())
                        .trailing(compact_tokens(m.context_window))
                        .badges(vec![
                            images.then_some((IconName::Image, TextColor::Status(Tone::Info))),
                            m.reasoning.then_some((IconName::Brain, TextColor::Accent)),
                        ])
                        .checked(checked)
                        .disabled(locked.as_ref().map(|p| format!("Locked by {p}")));
                    match providers.iter_mut().find(|(p, _)| *p == m.provider) {
                        Some((_, list)) => list.push(item),
                        None => providers.push((m.provider.clone(), vec![item])),
                    }
                }
                let mut providers: Vec<_> = providers
                    .into_iter()
                    .map(|(provider, items)| (provider_display_name(&provider), items))
                    .collect();
                providers.sort_by(|a, b| a.0.cmp(&b.0));
                providers
                    .into_iter()
                    .map(|(provider, items)| PickerSection::new(Some(provider), items))
                    .collect()
            }
            Panel::Permission => {
                let current = view.resolution.permission();
                let locked = view.resolution.locked_by("/permissionRuleSetId");
                let items = state
                    .rule_sets
                    .iter()
                    .filter(|r| r.id != "baseline" && r.enabled)
                    .filter(|r| !view.child || r.id == "read_only" || r.id == "autonomous")
                    .map(|r| {
                        let group = if r.source.to_string() == "builtin" {
                            "Built-in"
                        } else {
                            "Custom"
                        };
                        let mut item = PickerItem::new(r.id.clone(), r.name.clone())
                            .icon(permission_icon(&r.id))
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
                    let mut item = PickerItem::new(skill.name.clone(), skill.name.clone())
                        .keyword(skill.description.clone())
                        .checked(view.resolution.skill_enabled(kind, &skill.name))
                        .disabled(
                            view.resolution
                                .locked_by(&pointer)
                                .map(|p| format!("Required by {p}")),
                        );
                    if view.child {
                        item = item.disabled(Some("Change skills in the lead conversation"));
                    }
                    (source, item)
                }) {
                    let (_, title, icon) = skill_group(&source);
                    match groups.last_mut() {
                        Some(group) if group.title.as_deref() == Some(title) => {
                            group.items.push(item)
                        }
                        _ => groups.push(PickerSection::new(Some(title), vec![item]).icon(icon)),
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
        picker.update(cx, |p, cx| {
            p.set_sections(list, cx);
            p.set_switch(switch, cx);
        });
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
            PickerEvent::Dismiss => self.close_panel(window, cx),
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
                if let Some((provider, model_id)) = id.split_once('/') {
                    let level = s
                        .view(target)
                        .map(|v| v.resolution.reasoning())
                        .unwrap_or(ThinkingLevel::Off);
                    let model = ModelRef {
                        provider: provider.to_string(),
                        model_id: model_id.to_string(),
                    };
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
            Popover::new(
                SharedString::from(format!("{panel:?}-popover")),
                trigger.open(open).disabled(!enabled).on_click(
                    cx.listener(move |this, _, window, cx| this.toggle_panel(panel, window, cx)),
                ),
            )
            .placement(PopoverPlacement::AboveStart)
            .arrow(true)
            .when(open, |p| p.when_some(picker, |p, picker| p.content(picker)))
            .on_dismiss(this.dismiss_handler(cx))
            .into_any_element()
        };
        if !profile_name.is_empty() {
            out.push(popover(
                self,
                Panel::Profile,
                PickerTrigger::new("composer-profile", "Agent profile")
                    .icon(profile_icon(&profile_name))
                    .label(profile_label),
                cx,
            ));
        }
        let model_icon = model
            .as_ref()
            .map(|m| provider_icon(&m.provider, &m.model_id))
            .unwrap_or(IconName::Boxes);
        let mut model_trigger = PickerTrigger::new("composer-model", "Model")
            .icon(model_icon)
            .label(model_label);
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
        out.push(popover(
            self,
            Panel::Permission,
            PickerTrigger::new("composer-permission", "Permissions")
                .icon(permission_icon(&permission))
                .label(permission_label),
            cx,
        ));
        out.push(popover(
            self,
            Panel::Skills,
            PickerTrigger::new(
                "composer-skills",
                SharedString::from(format!("Skills ({enabled_skills}/{total_skills})")),
            )
            .icon(IconName::BookOpen)
            .dot(skills_overridden),
            cx,
        ));
        if total_subagents > 0 {
            out.push(popover(
                self,
                Panel::Agents,
                PickerTrigger::new(
                    "composer-agents",
                    SharedString::from(format!(
                        "Sub-agents ({available_subagents}/{total_subagents})"
                    )),
                )
                .icon(IconName::Users)
                .dot(agents_overridden),
                cx,
            ));
        }
        out
    }
}
