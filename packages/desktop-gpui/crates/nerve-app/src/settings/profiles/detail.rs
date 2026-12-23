//! One profile's page (the web's `ProfileDetail`): its actions, the Profile
//! fields, then what it changes. Built-in profiles are read-only with
//! Customize; a user or project profile changed outside Nerve waits for
//! review before it applies.

use gpui::{
    AnyElement, App, Context, ElementId, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div,
    prelude::FluentBuilder, rems,
};
use nerve_ui::components::{
    Callout, Confirm, ConfirmDialog, ContextMenu, EmptyState, FieldRow, MenuEntry, PageItem,
    PageList, Popover, PopoverPlacement, RowText, Select, SettingsSection, TipBadge,
};
use nerve_ui::prelude::*;
use serde_json::{Value, json};

use super::catalog::{Kind, Origin, Row, row_id};
use super::changes::{
    AddItem, Candidate, Change, Draft, Mode, addable, changes, sections, with_mode,
};
use super::list::pointer;
use super::page::{NOT_WRITTEN, ProfilesPage, loading};
use super::summary::value_text;
use crate::composer::settings::skill_kind;
use crate::settings::layered::Layer;
use crate::settings::page::PageEvent;
use crate::settings::tools::model::ROWS;
use crate::settings::ui::{
    AgentNotices, LevelMenu, agent_notices, item_review_callout, item_review_sections,
    layer_enabled_table,
};

fn small(id: impl Into<ElementId>, label: &'static str) -> Button {
    Button::new(id, label)
        .style(ButtonStyle::Outlined)
        .size(ControlSize::Small)
}

/// The order skills are offered in (`skillSourceOrder`).
const SKILL_SOURCES: [&str; 5] = ["project", "user", "agentBrowser", "browserValet", "nerve"];

impl ProfilesPage {
    pub(super) fn detail(
        &mut self,
        item: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        if self.listings.is_none() {
            return vec![("", loading())];
        }
        let Some(row) = self.row_of(item) else {
            return vec![("", self.not_found(item, cx))];
        };
        let mut blocks: Vec<(&'static str, AnyElement)> = vec![("", self.actions(&row, cx))];
        blocks.extend(
            agent_notices(&self.documents, AgentNotices::Page, cx)
                .into_iter()
                .map(|notice| ("", notice)),
        );
        blocks.extend(self.notices(cx));
        if let Some(error) = self.errors.get(item).cloned() {
            blocks.push(("", self.write_error(&row, error, cx)));
        }
        let project = self.documents.read(cx).project_name(cx);
        let review = self.review.as_ref().map(|r| r.review.clone());
        match &review {
            Some(review) if row.untrusted() => blocks.extend(
                item_review_callout(review, "Nerve doesn't offer or use it", cx)
                    .map(|callout| ("", callout)),
            ),
            _ if row.replaced => {
                blocks.push(("", self.replaced_callout(&row, project.is_some(), cx)))
            }
            _ if row.origin == Origin::Builtin => {
                blocks.push(("", self.builtin_callout(&row, project.is_some(), cx)))
            }
            _ => {}
        }
        for (ix, d) in row
            .entry
            .diagnostics
            .iter()
            .filter(|d| d.code != "needs-review" && d.code != "declined")
            .enumerate()
        {
            blocks.push(("", self.diagnostic(&row, ix, &d.code, &d.pointer, cx)));
        }
        if self.kind == Kind::Subagent {
            blocks.extend(
                self.launch_model_warnings(&row, cx)
                    .into_iter()
                    .map(|warning| ("", warning)),
            );
        }
        if let Some(definition) = row.definition().cloned() {
            if self.kind == Kind::Subagent && row.launchable() {
                let switches = self.switches(&row, cx);
                let locked = self.documents.read(cx).locked();
                blocks.push((
                    "",
                    layer_enabled_table(
                        "The main agent can launch it.",
                        project,
                        row.origin == Origin::Project,
                        locked,
                        switches,
                    ),
                ));
            }
            blocks.push(("profile", self.profile_section(&row, &definition, cx)));
            blocks.push(("changes", self.changes_section(&row, &definition, cx)));
            if let Some(review) = review.filter(|_| row.untrusted()) {
                blocks.extend(item_review_sections(&review, window, cx));
            }
        } else {
            blocks.push((
                "",
                EmptyState::new(
                    "This profile can't be read",
                    "Repair the file or reload it from disk.",
                )
                .card()
                .into_any_element(),
            ));
        }
        blocks
    }

    /// Labelled buttons under the description; the title row stays free.
    fn actions(&self, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let mut actions = h_flex().flex_wrap().gap_2();
        let item = row.id();
        if row.definition().is_some() {
            let (page, item) = (cx.weak_entity(), item.clone());
            actions = actions.child(
                small("profile-duplicate", "Duplicate")
                    .icon(IconName::Copy)
                    .disabled(self.busy)
                    .on_click(move |_, window, cx| {
                        let _ = page.update(cx, |this, cx| this.duplicate(&item, window, cx));
                    }),
            );
        }
        let documents = self.documents.read(cx);
        let writable = row.origin != Origin::Builtin;
        if writable
            && !row.entry.path.is_empty()
            && let Some(project) = documents.project_id().map(str::to_string)
        {
            let hub = documents.hub().clone();
            let path = row.entry.path.clone();
            actions = actions.child(
                small("profile-open-file", "Open file")
                    .icon(IconName::FileText)
                    .on_click(move |_, _, cx| {
                        hub.update(cx, |hub, cx| {
                            if hub.selected_project(cx) != Some(project.as_str()) {
                                hub.select_project(project.clone(), cx);
                            }
                            hub.open_file(&path, None, cx);
                        });
                    }),
            );
        }
        if row.definition().is_some()
            && !row.untrusted()
            && let Some(review) = self.review.as_ref().map(|r| r.review.clone())
        {
            actions = actions.child(
                small("profile-review", "Review")
                    .icon(IconName::ShieldCheck)
                    .on_click(move |_, _, cx| review.update(cx, |r, cx| r.trust(cx))),
            );
        }
        if writable && row.entry.local {
            let page = cx.weak_entity();
            let lower = row.entry.shadows.as_ref().map(|lower| {
                if lower == "builtin" {
                    "built-in"
                } else {
                    "User"
                }
            });
            let confirm = match lower {
                Some(lower) => Confirm {
                    title: format!("Revert to the {lower} version?").into(),
                    description: Some(
                        format!(
                            "All changes to this copy are discarded and the {lower} version \
                             applies again. Existing conversations are unchanged."
                        )
                        .into(),
                    ),
                    confirm_label: "Revert".into(),
                    destructive: true,
                },
                None => Confirm {
                    title: "Delete profile?".into(),
                    description: Some(
                        "The profile is removed from these settings. Existing conversations are \
                         unchanged."
                            .into(),
                    ),
                    confirm_label: "Delete profile".into(),
                    destructive: true,
                },
            };
            let button = match lower {
                Some(_) => small("profile-remove", "Revert").icon(IconName::RotateCcw),
                None => small("profile-remove", "Delete")
                    .icon(IconName::Trash2)
                    .style(ButtonStyle::Destructive),
            };
            actions = actions.child(button.disabled(self.busy).on_click(move |_, window, cx| {
                let (page, item) = (page.clone(), item.clone());
                ConfirmDialog::open(
                    Confirm {
                        title: confirm.title.clone(),
                        description: confirm.description.clone(),
                        confirm_label: confirm.confirm_label.clone(),
                        destructive: confirm.destructive,
                    },
                    move |_, cx| {
                        let _ = page.update(cx, |this, cx| this.remove(&item, cx));
                    },
                    window,
                    cx,
                );
            }));
        }
        actions.into_any_element()
    }

    fn write_error(&self, row: &Row, error: String, cx: &mut Context<Self>) -> AnyElement {
        let (page, item) = (cx.weak_entity(), row.id());
        Callout::new("profile-error", Tone::Destructive, error)
            .action(
                small("profile-error-reload", "Reload").on_click(move |_, _, cx| {
                    let item = item.clone();
                    let _ = page.update(cx, |this, cx| this.reload_files(Some(item), cx));
                }),
            )
            .into_any_element()
    }

    fn replaced_callout(&self, row: &Row, project: bool, cx: &mut Context<Self>) -> AnyElement {
        let place = if project { " in this project" } else { "" };
        let text = format!("Replaced by the project copy. Changes here have no effect{place}.");
        let (page, copy) = (cx.weak_entity(), row_id(Origin::Project, &row.entry.name));
        let open = small("profile-open-copy", "Open the copy").on_click(move |_, _, cx| {
            let copy = copy.clone();
            let _ = page.update(cx, |_, cx| cx.emit(PageEvent::Open(copy)));
        });
        Callout::new("profile-replaced", Tone::Neutral, text)
            .action(open)
            .into_any_element()
    }

    fn builtin_callout(&self, row: &Row, project: bool, cx: &mut Context<Self>) -> AnyElement {
        let (page, item) = (cx.weak_entity(), row.id());
        let customize = LevelMenu::new("profile-customize", "Customize")
            .project(project)
            .disabled(self.busy || row.definition().is_none())
            .on_select(move |layer, _, cx| {
                let _ = page.update(cx, |this, cx| this.customize(&item, layer, cx));
            });
        Callout::new(
            "profile-builtin",
            Tone::Neutral,
            "Built-in profiles are read-only. Customize saves a copy with the same ID that \
             replaces this one.",
        )
        .action(customize)
        .into_any_element()
    }

    /// A copy with the same ID in `layer`, which replaces the profile there.
    fn customize(&mut self, item: &str, layer: Layer, cx: &mut Context<Self>) {
        let Some(definition) = self.row_of(item).and_then(|r| r.definition().cloned()) else {
            return;
        };
        let create = self.create_file(layer, definition, cx);
        let item = item.to_string();
        cx.spawn(async move |this, cx| {
            let result = create.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(copy) => cx.emit(PageEvent::Open(copy)),
                    Err(e) => {
                        this.errors.insert(item, e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn diagnostic(
        &self,
        row: &Row,
        ix: usize,
        code: &str,
        at: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (page, item) = (cx.weak_entity(), row.id());
        let reload =
            small(("profile-diagnostic-reload", ix), "Reload").on_click(move |_, _, cx| {
                let item = item.clone();
                let _ = page.update(cx, |this, cx| this.reload_files(Some(item), cx));
            });
        let mut actions = h_flex().gap_2().child(reload);
        if row.origin != Origin::Builtin {
            let (page, item) = (cx.weak_entity(), row.id());
            actions = actions.child(
                small(("profile-repair", ix), "Repair…")
                    .disabled(self.busy)
                    .on_click(move |_, window, cx| {
                        let _ = page.update(cx, |this, cx| this.repair(&item, window, cx));
                    }),
            );
        }
        Callout::new(
            ("profile-diagnostic", ix),
            Tone::Warning,
            format!("{code}: {at}"),
        )
        .action(actions)
        .into_any_element()
    }

    /// Launch settings from before profiles had a model outrank it.
    fn launch_model_warnings(&self, row: &Row, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let name = row.entry.name.clone();
        let recommended = |key: &str| {
            let definition = row.definition();
            let of = |part: &str| definition.and_then(|d| d[part].get(key).cloned());
            of("requirements").or_else(|| of("recommendations"))
        };
        let mut out = Vec::new();
        for (layer, place) in [(Layer::User, ""), (Layer::Project, " in this project")] {
            let Some(own) = self.choices(layer, cx) else {
                continue;
            };
            let own = &own["subagents"][name.as_str()];
            let (model, level) = (&own["model"], &own["reasoningLevel"]);
            let same =
                |own: &Value, key: &str| own.is_null() || recommended(key).as_ref() == Some(own);
            if (model.is_null() && level.is_null())
                || (same(model, "model") && same(level, "reasoningLevel"))
            {
                continue;
            }
            let text = format!(
                "Launches use {}{} from an earlier launch setting{place}, which outranks this \
                 profile's model.",
                model["modelId"].as_str().unwrap_or("the profile model"),
                level
                    .as_str()
                    .map(|level| format!(" · {level}"))
                    .unwrap_or_default()
            );
            let (page, name) = (cx.weak_entity(), name.clone());
            let clear = small(("profile-model-clear", layer as usize), "Use profile model")
                .disabled({
                    let documents = self.documents.read(cx);
                    documents.saving(layer) || (layer == Layer::User && documents.user_locked())
                })
                .on_click(move |_, _, cx| {
                    let resets = vec![pointer(&name, "model"), pointer(&name, "reasoningLevel")];
                    let _ = page.update(cx, |this, cx| {
                        this.documents.update(cx, |documents, cx| {
                            documents.save(layer, json!({}), resets, cx).detach()
                        })
                    });
                });
            out.push(
                Callout::new(("profile-model", layer as usize), Tone::Warning, text)
                    .action(clear)
                    .into_any_element(),
            );
        }
        out
    }

    fn not_found(&self, item: &str, cx: &mut Context<Self>) -> AnyElement {
        let (back, reload) = (cx.weak_entity(), cx.weak_entity());
        let actions = h_flex()
            .gap_2()
            .child(
                small("profile-back", "Back to profiles").on_click(move |_, _, cx| {
                    let _ = back.update(cx, |_, cx| cx.emit(PageEvent::Back));
                }),
            )
            .child(small("profile-reload", "Reload").on_click(move |_, _, cx| {
                let _ = reload.update(cx, |this, cx| this.reload_files(None, cx));
            }));
        EmptyState::new(
            "Profile not found",
            format!("No profile is registered as “{item}”."),
        )
        .card()
        .action(actions)
        .into_any_element()
    }

    /// Label, ID, when to use and used as.
    fn profile_section(&self, row: &Row, definition: &Value, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().colors.text.muted;
        let read_only = row.origin == Origin::Builtin;
        for input in [&self.label, &self.when] {
            input.update(cx, |input, cx| input.set_disabled(read_only, cx));
        }
        let used_as = definition["usableBy"]
            .as_str()
            .unwrap_or("lead")
            .to_string();
        let (page, item) = (cx.weak_entity(), row.id());
        let select = Select::new(
            "profile-used-as",
            "Used as",
            vec![
                ("lead".into(), "Main agent".into()),
                ("subagent".into(), "Sub-agent".into()),
                ("both".into(), "Both".into()),
            ],
            used_as.clone(),
        )
        .full_width()
        .disabled(read_only || self.busy)
        .on_change(move |value: &SharedString, _, cx| {
            if value.as_ref() == used_as {
                return;
            }
            let value = value.to_string();
            let _ = page.update(cx, |this, cx| {
                let Some(row) = this.row_of(&item) else {
                    return;
                };
                this.edit_file(
                    &row,
                    move |mut next| {
                        next["usableBy"] = value.into();
                        Ok(next)
                    },
                    cx,
                )
                .detach();
            });
        });
        SettingsSection::new("profile-head", "Profile")
            .divided()
            .row(
                FieldRow::new(RowText::new("Label")).control(
                    div()
                        .w_full()
                        .when(read_only, |el| el.opacity(0.5))
                        .child(TextInput::new(&self.label)),
                ),
            )
            .row(
                FieldRow::new(RowText::new("ID").description(
                    "Agents use this ID to refer to the profile. Duplicate to choose a \
                     different ID.",
                ))
                .control(
                    div()
                        .truncate()
                        .text_color(muted)
                        .child(row.entry.name.clone()),
                ),
            )
            .row(
                FieldRow::new(
                    RowText::new("When to use")
                        .description("The agent reads this to decide when to use the profile."),
                )
                .stacked(true)
                .control(
                    div()
                        .w_full()
                        .when(read_only, |el| el.opacity(0.5))
                        .child(TextInput::new(&self.when).min_lines(2.).max_lines(6.)),
                ),
            )
            .row(FieldRow::new(RowText::new("Used as")).control(select))
            .into_any_element()
    }

    /// The effective value of a setting at the profile's level.
    pub(super) fn effective(
        &self,
        row: &Row,
        read: impl Fn(&Value) -> Option<Value>,
        cx: &App,
    ) -> Option<Value> {
        let documents = self.documents.read(cx);
        let project = (row.origin == Origin::Project)
            .then(|| self.choices(Layer::Project, cx))
            .flatten();
        project
            .as_ref()
            .and_then(&read)
            .or_else(|| self.choices(Layer::User, cx).as_ref().and_then(&read))
            .or_else(|| documents.inherited(Layer::User).and_then(&read))
    }

    /// Where a new change of a tool starts: the user's current value.
    pub(super) fn seed_tool(&self, row: &Row, tool: &str, cx: &App) -> Value {
        let documents = self.documents.read(cx);
        let inherited = documents
            .inherited(Layer::User)
            .cloned()
            .unwrap_or_default();
        let user = self.choices(Layer::User, cx).unwrap_or_default();
        let project = (row.origin == Origin::Project)
            .then(|| self.choices(Layer::Project, cx))
            .flatten()
            .unwrap_or_default();
        crate::settings::tools::model::payload(tool, &inherited, &[&user, &project])
    }

    fn candidates(&self, row: &Row, usable_by: &str, cx: &App) -> (Vec<Candidate>, Vec<Candidate>) {
        let tools = ROWS
            .iter()
            .filter(|t| usable_by != "subagent" || !["subagents", "plan_present"].contains(&t.id))
            .map(|t| Candidate {
                key: format!("tool:{}", t.id),
                label: t.label.to_string(),
                default_on: (!t.always).then(|| {
                    self.seed_tool(row, t.id, cx)["enabled"]
                        .as_bool()
                        .unwrap_or(true)
                }),
            })
            .collect();
        let skills = SKILL_SOURCES
            .iter()
            .filter(|source| **source != "project" || row.origin == Origin::Project)
            .flat_map(|source| self.skills.iter().filter(move |s| s["source"] == *source))
            .filter_map(|skill| {
                let name = skill["name"].as_str()?.to_string();
                let kind = skill_kind(skill["source"].as_str()?).to_string();
                let on = self
                    .effective(
                        row,
                        |d| {
                            let skills = &d["skills"];
                            skills[kind.as_str()]
                                .get(&name)
                                .or_else(|| skills["defaults"].get(kind.as_str()))
                                .cloned()
                        },
                        cx,
                    )
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                Some(Candidate {
                    key: format!("skill:{kind}:{name}"),
                    label: name,
                    default_on: Some(on),
                })
            })
            .collect();
        (tools, skills)
    }

    fn add_menu(
        &self,
        row: &Row,
        definition: &Value,
        primary: bool,
        cx: &mut Context<Self>,
    ) -> AddMenu {
        let usable_by = definition["usableBy"].as_str().unwrap_or("lead");
        let (tools, skills) = self.candidates(row, usable_by, cx);
        let groups = addable(&changes(definition), tools, skills);
        let (page, item) = (cx.weak_entity(), row.id());
        AddMenu {
            primary,
            disabled: self.busy || groups.is_empty(),
            groups,
            on_add: std::rc::Rc::new(move |add, window, cx| {
                let _ = page.update(cx, |this, cx| this.add(&item, add, window, cx));
            }),
        }
    }

    fn add(&mut self, item: &str, add: &AddItem, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row) = self.row_of(item) else {
            return;
        };
        let tool = add.key.strip_prefix("tool:");
        let seed = tool.map(|tool| self.seed_tool(&row, tool, cx));
        let Some(on) = add.turns_to else {
            let value = match add.key.as_str() {
                "compaction" => {
                    json!({ "auto": true, "profile": "balanced", "customTriggerPercent": 80 })
                }
                "instructions" => "".into(),
                _ => seed.unwrap_or_default(),
            };
            let draft = Draft {
                key: add.key.clone(),
                mode: Mode::Recommend,
                value,
            };
            self.open_editor(item, draft, add.label.clone(), window, cx);
            return;
        };
        let value = match seed {
            Some(mut seed) => {
                seed["enabled"] = on.into();
                seed
            }
            None => on.into(),
        };
        let draft = Draft {
            key: add.key.clone(),
            mode: Mode::Recommend,
            value,
        };
        self.persist_change(&row, draft, cx).detach();
    }

    fn change_item(&self, row: &Row, change: &Change, cx: &mut Context<Self>) -> PageItem {
        let id = SharedString::from(format!("change-{}", change.key));
        let title = change.title().to_string();
        let value = self.with_names(|names| value_text(change, names));
        let mut item = PageItem::new(id.clone(), title.clone()).summary(if value.is_empty() {
            NOT_WRITTEN.to_string()
        } else {
            // One line, whatever the instructions' line breaks.
            value.split_whitespace().collect::<Vec<_>>().join(" ")
        });
        let required = change.mode == Some(Mode::Require);
        if change.mode.is_some() {
            let (text, tone, tip) = if required {
                (
                    "Required",
                    Tone::Info,
                    "Locked: conversations using this profile can't change it.",
                )
            } else {
                (
                    "Recommended",
                    Tone::Success,
                    "Applied when the profile starts; the conversation can still change it.",
                )
            };
            let badge = TipBadge::new(SharedString::from(format!("{id}-mode")), text, tip);
            item = item.badge(badge.tone(tone));
        }
        if row.origin == Origin::Builtin {
            return item.no_chevron();
        }
        let draft = Draft::from(change);
        if change.mode.is_some() {
            let (icon, hint, next) = if required {
                (
                    IconName::Lock,
                    "Required: locked while this profile applies. Click to only recommend.",
                    Mode::Recommend,
                )
            } else {
                (
                    IconName::LockOpen,
                    "Recommended: used unless the conversation chooses another value. Click to \
                     require.",
                    Mode::Require,
                )
            };
            let toggled = with_mode(&draft, next);
            item = item.action(self.change_action(row, &id, "mode", icon, hint, toggled, cx));
        }
        let removed = with_mode(&draft, Mode::Settings);
        let remove = format!("Remove {title} change");
        item = item.action(self.change_action(
            row,
            &id,
            "remove",
            IconName::Trash2,
            remove,
            removed,
            cx,
        ));
        let (page, target) = (cx.weak_entity(), row.id());
        let heading = title.clone();
        item.on_open(format!("Edit {title}"), move |window, cx| {
            let (target, draft, heading) = (target.clone(), draft.clone(), heading.clone());
            let _ = page.update(cx, |this, cx| {
                this.open_editor(&target, draft, heading, window, cx)
            });
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn change_action(
        &self,
        row: &Row,
        id: &SharedString,
        part: &str,
        icon: IconName,
        label: impl Into<SharedString>,
        draft: Draft,
        cx: &mut Context<Self>,
    ) -> IconButton {
        let (page, item) = (cx.weak_entity(), row.id());
        IconButton::new(SharedString::from(format!("{id}-{part}")), icon, label)
            .size(ControlSize::Small)
            .disabled(self.busy)
            .on_click(move |_, _, cx| {
                let (item, draft) = (item.clone(), draft.clone());
                let _ = page.update(cx, |this, cx| {
                    if let Some(row) = this.row_of(&item) {
                        this.persist_change(&row, draft, cx).detach();
                    }
                });
            })
    }

    fn changes_section(&self, row: &Row, definition: &Value, cx: &mut Context<Self>) -> AnyElement {
        let read_only = row.origin == Origin::Builtin;
        let all = changes(definition);
        let mut section = SettingsSection::new("profile-changes", "Changes")
            .description("Starts from your settings; change only what this profile needs.")
            .info(
                "Recommended changes apply when the profile starts and can be changed in the \
                 conversation. Required ones are locked.",
            )
            .bare();
        if all.is_empty() {
            let mut empty = EmptyState::new(
                "Uses your defaults",
                if read_only {
                    "Customize this profile to add changes."
                } else {
                    "Add a change to override one setting for this profile."
                },
            )
            .card();
            if !read_only {
                empty = empty.action(self.add_menu(row, definition, true, cx));
            }
            return section.row(empty).into_any_element();
        }
        if !read_only {
            section = section.action(self.add_menu(row, definition, false, cx));
        }
        let body: Vec<_> = sections(&all)
            .into_iter()
            .map(|(title, rows)| {
                let rows: Vec<PageItem> = rows
                    .into_iter()
                    .map(|change| self.change_item(row, change, cx))
                    .collect();
                v_flex()
                    .w_full()
                    .gap_1p5()
                    .child(GroupLabel::new(title).flush())
                    .child(PageList::new(title, title).rows(rows))
            })
            .collect();
        section
            .row(v_flex().w_full().gap_3().children(body))
            .into_any_element()
    }
}

type OnAdd = std::rc::Rc<dyn Fn(&AddItem, &mut Window, &mut App)>;

/// "Add a change": the settings the profile can still change, by group.
#[derive(IntoElement)]
struct AddMenu {
    primary: bool,
    disabled: bool,
    groups: Vec<(&'static str, Vec<AddItem>)>,
    on_add: OnAdd,
}

impl RenderOnce for AddMenu {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let open = window.use_keyed_state("profile-add:open", cx, |_, _| false);
        let is_open = *open.read(cx) && !self.disabled;
        let view = window.current_view();
        let set_open = move |value: bool, cx: &mut App| {
            open.update(cx, |open, _| *open = value);
            cx.notify(view);
        };
        let toggle = set_open.clone();
        let style = if self.primary {
            ButtonStyle::Solid
        } else {
            ButtonStyle::Outlined
        };
        let trigger = Button::new("profile-add", "Add a change")
            .icon(IconName::Plus)
            .style(style)
            .size(ControlSize::Small)
            .disabled(self.disabled)
            .selected(is_open)
            .on_click(move |_, _, cx| toggle(!is_open, cx));
        let mut entries = Vec::new();
        for (ix, (group, items)) in self.groups.into_iter().enumerate() {
            if ix > 0 {
                entries.push(MenuEntry::Separator);
            }
            entries.push(MenuEntry::Header(group.into()));
            for item in items {
                let on_add = self.on_add.clone();
                let turns_to = item.turns_to;
                let mut entry = MenuEntry::item(item.label.clone(), move |window, cx| {
                    on_add(&item, window, cx)
                });
                if let Some(on) = turns_to {
                    entry = entry.shortcut(if on { "On" } else { "Off" });
                }
                entries.push(entry);
            }
        }
        let dismiss = set_open.clone();
        let menu = ContextMenu::new("profile-add-menu", entries)
            .aria_label("Add a change")
            .focus_first()
            .on_dismiss(move |_, cx| set_open(false, cx));
        Popover::new("profile-add:popover", trigger)
            .placement(PopoverPlacement::BelowEnd)
            .when(is_open, |p| {
                p.content(
                    div()
                        .id("profile-add-list")
                        .w(rems(15.))
                        .max_h(rems(20.))
                        .overflow_y_scroll()
                        .child(menu),
                )
            })
            .on_dismiss(move |_, cx| dismiss(false, cx))
    }
}
