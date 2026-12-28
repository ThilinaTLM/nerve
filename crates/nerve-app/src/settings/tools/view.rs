use std::collections::BTreeSet;

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, IntoElement, ParentElement,
    SharedString, Styled, Subscription, Window, div, prelude::FluentBuilder, rems,
};
use nerve_ui::components::{Callout, EmptyState, PageItem, SearchField};
use nerve_ui::prelude::*;
use serde_json::{Value, json};

use super::dialog::{self, ToolDialogInput};
use super::links::{Accounts, Extension, Fix, core_tool_state, extension_tool_state};
use super::model::{
    EXTENSION_TOGGLES, ROWS, ToolRow, mutation, payload, settings_summary, tool_label,
};
use crate::hub::HubEvent;
use crate::settings::api::Method;
use crate::settings::documents::{AgentDocument, AgentDocuments};
use crate::settings::general;
use crate::settings::layered::{Layer, Layered, apply_layer_change};
use crate::settings::page::{PageContext, PageEvent, PageHeader, PageLayout, SettingsPage};
use crate::settings::project_columns::{self, ColumnPage, ProjectColumns};
use crate::settings::project_page_diffs::{OverridePage, agent_override_pointers};
use crate::settings::state::lead_profiles;
use crate::settings::ui::{
    AgentNotices, LayerSwitches, Origin, OriginGroup, ProjectColumnsToggle, ProjectOverrideMark,
    agent_notices,
};
use crate::settings_target::SettingsTarget;

/// Search appears on lists at least this long (`SETTINGS_SEARCH_MIN`).
const SEARCH_MIN: usize = 20;

/// An extension's tool as `tool.list` describes it.
struct ExtensionTool {
    name: String,
    description: String,
    extension: String,
}

/// What the rows read of the two documents.
struct Layers {
    inherited: Value,
    user: Value,
    /// The project's file; `None` without a project or while locked.
    project: Option<Value>,
    user_choices: Value,
    project_choices: Option<Value>,
}

impl Layers {
    fn payload(&self, layer: Layer, id: &str) -> Value {
        match (layer, &self.project) {
            (Layer::Project, Some(project)) => payload(id, &self.inherited, &[&self.user, project]),
            _ => payload(id, &self.inherited, &[&self.user]),
        }
    }

    fn enabled(&self, id: &str) -> Layered<bool> {
        let choice = |document: &Value| document["tools"][id]["enabled"].as_bool();
        Layered {
            builtin_default: self.inherited["tools"][id]["enabled"] == true,
            user: choice(&self.user_choices),
            project: self.project_choices.as_ref().and_then(choice),
        }
    }
}

pub struct ToolsPage {
    documents: Entity<AgentDocuments>,
    tools: Vec<ExtensionTool>,
    /// `None` until read, or when it could not be.
    extensions: Option<Vec<Extension>>,
    accounts: Accounts,
    profiles: Vec<(String, String)>,
    /// Bumped per read; late answers are dropped.
    generation: u64,
    search: Entity<TextArea>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PageEvent> for ToolsPage {}

impl ToolsPage {
    pub fn new(ctx: PageContext, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let documents = ctx.documents;
        let hub = documents.read(cx).hub().clone();
        let search = cx.new(|cx| {
            TextArea::new(cx)
                .single_line(true)
                .placeholder("Search tools")
        });
        let subscriptions = vec![
            cx.observe(&documents, |_, _, cx| cx.notify()),
            cx.observe(&search, |_, _, cx| cx.notify()),
            cx.subscribe(&hub, |this: &mut Self, _, event, cx| match event {
                HubEvent::Connected | HubEvent::WorkbenchConnected => this.load(cx),
                HubEvent::WorkbenchNotice { event_type, .. }
                    if ["extension", "accounts.", "agentProfiles."]
                        .iter()
                        .any(|p| event_type.starts_with(p))
                        || event_type == "configuration.decided" =>
                {
                    this.load(cx)
                }
                _ => {}
            }),
        ];
        let mut this = Self {
            documents,
            tools: Vec::new(),
            extensions: None,
            accounts: Accounts::default(),
            profiles: Vec::new(),
            generation: 0,
            search,
            _subscriptions: subscriptions,
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        let documents = self.documents.read(cx);
        let api = documents.api();
        let project = documents.project_id().map(str::to_string);
        let scope = documents
            .scope(Layer::Project)
            .unwrap_or_else(|| json!({ "scope": "user" }));
        let tools = api.call(Method::ToolList, json!({}));
        let extensions = api.call(Method::ExtensionsGet, json!({ "target": scope }));
        let accounts = api.call(Method::AccountsList, json!({}));
        let profiles = api.call(Method::ProfilesList, json!({ "scope": scope }));
        cx.spawn(async move |this, cx| {
            let (tools, extensions) = (tools.await, extensions.await);
            let (accounts, profiles) = (accounts.await, profiles.await);
            let _ = this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                if let Ok(value) = tools {
                    this.tools = value["tools"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|tool| {
                            Some(ExtensionTool {
                                name: tool["name"].as_str()?.into(),
                                description: tool["description"].as_str().unwrap_or("").into(),
                                extension: tool["extension"].as_str()?.into(),
                            })
                        })
                        .collect();
                }
                if let Ok(value) = extensions {
                    this.extensions = serde_json::from_value(value["extensions"].clone())
                        .inspect_err(|e| tracing::warn!("extensions.get: {e}"))
                        .ok();
                }
                if let Ok(value) = accounts {
                    this.accounts = serde_json::from_value::<Accounts>(value)
                        .inspect_err(|e| tracing::warn!("accounts.list: {e}"))
                        .unwrap_or_default()
                        .visible(project.as_deref());
                }
                if let Ok(value) = profiles {
                    this.profiles = lead_profiles(&value["profiles"]);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// `None` until the documents the page needs are read.
    fn layers(&self, cx: &App) -> Option<Layers> {
        let documents = self.documents.read(cx);
        let read = |layer| match documents.document(layer) {
            Some(AgentDocument::Available {
                overrides,
                inherited,
                ..
            }) => Some((overrides, inherited)),
            _ => None,
        };
        let (user, inherited) = read(Layer::User)?;
        let project = match documents.project_id() {
            Some(_) => Some(read(Layer::Project)?),
            None => None,
        };
        let project = project.filter(|_| !documents.locked());
        Some(Layers {
            inherited: inherited.clone(),
            user: user.clone(),
            project: project.map(|(overrides, _)| overrides.clone()),
            user_choices: general::normalize(user, inherited),
            project_choices: project
                .map(|(overrides, inherited)| general::normalize(overrides, inherited)),
        })
    }

    fn profile_label(&self, name: &str) -> String {
        self.profiles
            .iter()
            .find(|(n, _)| n == name)
            .map_or_else(|| name.to_string(), |(_, label)| label.clone())
    }

    fn write_enabled(&mut self, layer: Layer, id: &str, choice: Option<bool>, cx: &mut App) {
        let (changes, resets) = match choice {
            Some(on) => (json!({ "tools": { id: { "enabled": on } } }), Vec::new()),
            None => (json!({}), vec![format!("/overrides/tools/{id}/enabled")]),
        };
        self.documents.update(cx, |documents, cx| {
            documents.save(layer, changes, resets, cx).detach()
        });
    }

    fn save_settings(&mut self, layer: Layer, id: &str, value: Value, cx: &mut Context<Self>) {
        let Some(layers) = self.layers(cx) else {
            return;
        };
        let own = match layer {
            Layer::User => layers.user_choices,
            Layer::Project => match layers.project_choices {
                Some(choices) => choices,
                None => return,
            },
        };
        let (changes, resets) = mutation(id, &value, &own);
        self.documents.update(cx, |documents, cx| {
            documents.save(layer, changes, resets, cx).detach()
        });
    }

    fn configure(&mut self, tool: &'static ToolRow, window: &mut Window, cx: &mut Context<Self>) {
        let Some(layers) = self.layers(cx) else {
            return;
        };
        let documents = self.documents.read(cx);
        // With a locked User layer only the project can be configured.
        let project_usable = documents.project_name(cx).is_some() && !documents.locked();
        if documents.saving(Layer::User) || (documents.user_locked() && !project_usable) {
            return;
        }
        let input = ToolDialogInput {
            tool,
            layered: documents.project_name(cx).is_some(),
            locked: documents.locked(),
            user_locked: documents.user_locked(),
            user: layers.payload(Layer::User, tool.id),
            project: layers.payload(Layer::Project, tool.id),
            profiles: self.profiles.clone(),
        };
        let page = cx.weak_entity();
        dialog::open(
            input,
            move |layer, value, cx| {
                let _ = page.update(cx, |this, cx| this.save_settings(layer, tool.id, value, cx));
            },
            window,
            cx,
        );
    }

    /// Opens an extension's page in this tab's project.
    fn open_extension(&self, extension: &str, section: &str, cx: &mut App) {
        let documents = self.documents.read(cx);
        let target = SettingsTarget {
            project_id: documents.project_id().map(str::to_string),
            page: "extensions".into(),
            item: Some(extension.into()),
            section: Some(section.into()),
        };
        let hub = documents.hub().clone();
        hub.update(cx, |hub, cx| hub.open_settings(target, cx));
    }

    /// The problem line and its link.
    fn with_problem(
        &self,
        mut item: PageItem,
        problem: Option<String>,
        fix: Option<Fix>,
        cx: &mut Context<Self>,
    ) -> PageItem {
        if let Some(problem) = problem {
            item = item.problem(problem);
        }
        if let Some(fix) = fix {
            let page = cx.weak_entity();
            item = item.problem_action(fix.label, move |_, cx| {
                let _ = page.update(cx, |this, cx| {
                    this.open_extension(&fix.extension, fix.section, cx)
                });
            });
        }
        item
    }
}

/// What one render of the list knows.
struct View {
    layers: Layers,
    project: Option<SharedString>,
    /// The project's column is shown beside User.
    columns: bool,
    locked: bool,
    user_locked: bool,
    saving: bool,
    /// Tools the project's file changes.
    overridden: BTreeSet<String>,
}

impl ToolsPage {
    fn view(&self, cx: &App) -> Option<View> {
        let layers = self.layers(cx)?;
        let documents = self.documents.read(cx);
        let project = documents.project_name(cx);
        let columns = project.is_some() && ProjectColumns::load(cx).shown(ColumnPage::Tools);
        let overridden = layers
            .project_choices
            .as_ref()
            .and_then(|c| c["tools"].as_object())
            .map(|tools| tools.keys().cloned().collect())
            .unwrap_or_default();
        Some(View {
            layers,
            project,
            columns,
            locked: documents.locked(),
            user_locked: documents.user_locked(),
            saving: documents.saving(Layer::User) || documents.saving(Layer::Project),
            overridden,
        })
    }

    fn override_mark(&self, item: PageItem, id: &str, view: &View) -> PageItem {
        match &view.project {
            Some(project) if !view.columns && view.overridden.contains(id) => {
                item.badge(ProjectOverrideMark::new(
                    SharedString::from(format!("tool-{id}-override")),
                    project.clone(),
                ))
            }
            _ => item,
        }
    }

    fn switches(
        &self,
        id: &str,
        name: &str,
        pending: bool,
        view: &View,
        cx: &mut Context<Self>,
    ) -> LayerSwitches {
        let value = view.layers.enabled(id);
        let on = |layer| view.layers.payload(layer, id)["enabled"] == true;
        let (user, set) = (on(Layer::User), value.project.is_some());
        let page = cx.weak_entity();
        let tool = id.to_string();
        let mut switches = LayerSwitches::new(
            SharedString::from(format!("tool-{id}")),
            name.to_string(),
            user,
        )
        .pending(pending)
        .locked(view.locked)
        .user_locked(view.user_locked)
        .disabled(view.saving)
        .on_change(move |layer, next, _, cx| {
            let _ = page.update(cx, |this, cx| {
                apply_layer_change(&value, layer, Some(next), |layer, choice| {
                    this.write_enabled(layer, &tool, choice, cx)
                });
            });
        });
        if view.columns
            && let Some(project) = &view.project
        {
            switches = switches.project(project.clone(), on(Layer::Project), set);
        }
        switches
    }

    /// "Always on" across the switch cells.
    fn always_on(view: &View, cx: &App) -> AnyElement {
        h_flex()
            .flex_none()
            .justify_center()
            .w(rems(if view.columns { 12. } else { 6. }))
            .text_role(TextRole::Caption)
            .text_color(cx.theme().colors.text.muted)
            .child("Always on")
            .into_any_element()
    }

    fn core_row(&self, row: &'static ToolRow, view: &View, cx: &mut Context<Self>) -> PageItem {
        let id = row.id;
        let from_extension = self
            .extensions
            .as_deref()
            .and_then(|extensions| core_tool_state(id, extensions, &self.accounts))
            .unwrap_or_default();
        let layer = if view.columns && !view.locked {
            Layer::Project
        } else {
            Layer::User
        };
        let summary = from_extension.summary.unwrap_or_else(|| {
            settings_summary(id, &view.layers.payload(layer, id), |name| {
                self.profile_label(name)
            })
            .unwrap_or_else(|| row.description.to_string())
        });
        let icon = match id {
            "bash" => IconName::SquareTerminal,
            "python_exec" => IconName::Code,
            "web_fetch" => IconName::Globe,
            "quick_script" => IconName::Zap,
            "plan_present" => IconName::ListChecks,
            "subagents" => IconName::Bot,
            _ => IconName::Wrench,
        };
        let mut item = PageItem::new(format!("tool-{id}"), row.label)
            .icon(icon)
            .summary(summary);
        item = if row.always {
            item.meta(Self::always_on(view, cx))
        } else {
            let item = self.override_mark(item, id, view);
            item.meta(self.switches(id, row.label, from_extension.disabled, view, cx))
        };
        if row.configurable {
            let page = cx.weak_entity();
            item = item.on_open(format!("Configure {}", row.label), move |window, cx| {
                let _ = page.update(cx, |this, cx| this.configure(row, window, cx));
            });
        }
        self.with_problem(item, from_extension.problem, from_extension.fix, cx)
    }

    fn extension_row(
        &self,
        tool: &ExtensionTool,
        owner: &Extension,
        view: &View,
        cx: &mut Context<Self>,
    ) -> PageItem {
        let id = tool.name.as_str();
        let label = tool_label(id);
        let state = extension_tool_state(id, owner, &self.accounts);
        let mut item = PageItem::new(format!("tool-{id}"), label.clone())
            .icon(IconName::Blocks)
            .summary(state.summary.unwrap_or_else(|| tool.description.clone()));
        item = if EXTENSION_TOGGLES.contains(&id) {
            let item = self.override_mark(item, id, view);
            item.meta(self.switches(id, &label, state.disabled, view, cx))
        } else {
            item.meta(Self::always_on(view, cx))
        };
        let (page, extension) = (cx.weak_entity(), tool.extension.clone());
        item = item.on_open(
            format!("Open {} extension settings", owner.metadata.name),
            move |_, cx| {
                let _ = page.update(cx, |this, cx| {
                    this.open_extension(&extension, "settings", cx)
                });
            },
        );
        self.with_problem(item, state.problem, state.fix, cx)
    }

    /// The tools of enabled extensions, grouped under their extension; a
    /// disabled one contributes none.
    fn groups(&self) -> Vec<(&Extension, Vec<&ExtensionTool>)> {
        let mut groups: Vec<(&Extension, Vec<&ExtensionTool>)> = Vec::new();
        for tool in &self.tools {
            let Some(owner) = self
                .extensions
                .iter()
                .flatten()
                .find(|e| e.metadata.id == tool.extension && e.enabled.value == true)
            else {
                continue;
            };
            match groups
                .iter_mut()
                .find(|(e, _)| e.metadata.id == owner.metadata.id)
            {
                Some((_, tools)) => tools.push(tool),
                None => groups.push((owner, vec![tool])),
            }
        }
        groups
    }
}

impl SettingsPage for ToolsPage {
    fn header(
        &mut self,
        _item: Option<&str>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageHeader {
        let Some(view) = self.view(cx).filter(|v| v.project.is_some()) else {
            return PageHeader::default();
        };
        let count = match self.documents.read(cx).document(Layer::Project) {
            Some(AgentDocument::Available {
                overrides,
                inherited,
                ..
            }) => agent_override_pointers(
                &general::normalize(overrides, inherited),
                OverridePage::Tools,
            )
            .len(),
            _ => 0,
        };
        let page = cx.weak_entity();
        let toggle = ProjectColumnsToggle::new(view.columns, count, move |shown, _, cx| {
            project_columns::set_shown(ColumnPage::Tools, shown, cx);
            let _ = page.update(cx, |_, cx| cx.notify());
        });
        PageHeader {
            actions: vec![toggle.into_any_element()],
            ..Default::default()
        }
    }

    fn blocks(
        &mut self,
        _item: Option<&str>,
        _layout: PageLayout,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        let mut blocks: Vec<(&'static str, AnyElement)> =
            agent_notices(&self.documents, AgentNotices::Page, cx)
                .into_iter()
                .map(|notice| ("", notice))
                .collect();
        let documents = self.documents.read(cx);
        let error = documents
            .error(Layer::User)
            .or_else(|| documents.error(Layer::Project))
            .map(str::to_string);
        if let Some(error) = &error {
            let documents = self.documents.clone();
            let reload = Button::new("tools-reload", "Reload")
                .style(ButtonStyle::Outlined)
                .size(ControlSize::Small)
                .on_click(move |_, _, cx| {
                    documents.update(cx, |documents, cx| {
                        documents.load(Layer::User, cx).detach();
                        documents.load(Layer::Project, cx).detach();
                    })
                });
            blocks.push((
                "",
                Callout::new("tools-error", Tone::Destructive, error.clone())
                    .action(reload)
                    .into_any_element(),
            ));
        }
        let Some(view) = self.view(cx) else {
            if error.is_none() {
                blocks.push(("", EmptyState::new("Loading…", "").into_any_element()));
            }
            return blocks;
        };
        let groups = self.groups();
        let total = ROWS.len() + groups.iter().map(|(_, t)| t.len()).sum::<usize>();
        let query = if total >= SEARCH_MIN {
            self.search.read(cx).text().to_lowercase()
        } else {
            String::new()
        };
        let matches = |label: &str, description: &str| {
            let text = format!("{label} {description}").to_lowercase();
            query.split_whitespace().all(|term| text.contains(term))
        };
        let rows: Vec<&'static ToolRow> = ROWS
            .iter()
            .filter(|r| matches(r.label, r.description))
            .collect();
        let groups: Vec<_> = groups
            .into_iter()
            .map(|(owner, mut tools)| {
                tools.retain(|t| matches(&tool_label(&t.name), &t.description));
                (owner, tools)
            })
            .filter(|(_, tools)| !tools.is_empty())
            .collect();
        if total >= SEARCH_MIN {
            let shown = rows.len() + groups.iter().map(|(_, t)| t.len()).sum::<usize>();
            let muted = cx.theme().colors.text.muted;
            let count = (!query.is_empty())
                .then(|| div().text_color(muted).child(format!("{shown} of {total}")));
            blocks.push((
                "",
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .w(rems(20.))
                            .max_w_full()
                            .child(SearchField::new(&self.search)),
                    )
                    .when_some(count, |el, count| el.child(count))
                    .into_any_element(),
            ));
        }
        let column = view.project.clone().filter(|_| view.columns);
        if !rows.is_empty() {
            let items: Vec<PageItem> = rows
                .into_iter()
                .map(|row| self.core_row(row, &view, cx))
                .collect();
            blocks.push((
                "",
                OriginGroup::new(Origin::Builtin, column.clone())
                    .locked(view.locked)
                    .note(
                        "Read, edit, ask_user and process tools are always on. Permissions \
                         govern them.",
                    )
                    .rows(items)
                    .into_any_element(),
            ));
        }
        for (owner, tools) in groups {
            let items: Vec<PageItem> = tools
                .into_iter()
                .map(|tool| self.extension_row(tool, owner, &view, cx))
                .collect();
            let name = owner.metadata.name.clone();
            let id = owner.metadata.id.clone();
            let page = cx.weak_entity();
            let open = IconButton::new(
                SharedString::from(format!("tools-open-{id}")),
                IconName::ArrowUpRight,
                format!("Open {name} extension settings"),
            )
            .size(ControlSize::Small)
            .on_click(move |_, _, cx| {
                let _ = page.update(cx, |this, cx| this.open_extension(&id, "settings", cx));
            });
            blocks.push((
                "",
                OriginGroup::new(Origin::Extension(name.clone().into()), column.clone())
                    .locked(view.locked)
                    .note(format!("Tools from the {name} extension."))
                    .action(open)
                    .rows(items)
                    .into_any_element(),
            ));
        }
        blocks
    }

    fn ready(&self, cx: &App) -> bool {
        self.layers(cx).is_some()
    }
}
