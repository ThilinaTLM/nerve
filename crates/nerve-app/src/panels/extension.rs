//! A panel that an extension brings: draws the components its code returned and reports
//! clicks and changed fields. The rules of the exchange are in
//! [`crate::extension_panels::session`].

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use gpui::{
    AnyElement, AnyView, App, AppContext as _, Context, Entity, InteractiveElement, IntoElement,
    ParentElement, Render, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    Subscription, Task, Window, div, prelude::FluentBuilder,
};
use nerve_client::contracts::operations::{
    ExtensionsPanelsEvent, ExtensionsPanelsGet, ExtensionsPanelsRestart,
};
use nerve_client::contracts::{
    ExtensionPanel, ExtensionPanelRef, ExtensionPanelView as Shown, ExtensionsPanelsEventParams,
    PanelButtonStyle, PanelEventKind, PanelModel, PanelModels, PanelNode, PanelOption,
    PanelTextRole, PanelTone,
};
use nerve_client::{Client, ClientError};
use nerve_ui::components::{
    Callout, CopyButton, EmptyState, PANEL_BODY_BOTTOM_PADDING, SegmentOption, SegmentedControl,
    Select, Switch, TextInput, panel_scroll_body,
};
use nerve_ui::prelude::*;
use serde_json::Value;

use crate::composer::settings::{ModelRef, ThinkingLevel};
use crate::composer::state::ComposerState;
use crate::extension_panels::session::{Request, Session};
use crate::markdown::MarkdownDoc;
use crate::shell::dock::{DockSide, EXTENSION_PANEL};
use crate::shell::panel::PanelHandle;
use crate::views::model_field::{ModelChoice, ModelChosen, ModelField};

/// How long typing has to pause before the extension hears about it.
const TYPING_PAUSE: Duration = Duration::from_millis(150);

struct Field {
    bind: String,
    area: Entity<TextArea>,
    _changes: Subscription,
}

pub struct ExtensionPanelView {
    client: Client,
    models: Option<Entity<ComposerState>>,
    panel: ExtensionPanelRef,
    title: SharedString,
    session: Session,
    shown: Option<Shown>,
    /// The request itself failed.
    failure: Option<SharedString>,
    /// By the key of their component.
    fields: HashMap<String, Field>,
    model_fields: HashMap<String, (Entity<ModelField>, Subscription)>,
    documents: HashMap<String, MarkdownDoc>,
    typing: Option<Task<()>>,
    visible: bool,
    scroll: ScrollHandle,
}

fn message(error: ClientError) -> SharedString {
    match error {
        ClientError::Protocol { message, .. } => message.into(),
        ClientError::NotConnected | ClientError::Disconnected | ClientError::Timeout => {
            "Nerve is not reachable.".into()
        }
        other => other.to_string().into(),
    }
}

impl ExtensionPanelView {
    pub fn new(
        project: &str,
        panel: &ExtensionPanel,
        client: Client,
        models: Option<Entity<ComposerState>>,
    ) -> Self {
        let mut session = Session::default();
        session.refresh();
        Self {
            client,
            models,
            panel: ExtensionPanelRef {
                project_id: project.to_owned(),
                extension_id: panel.extension_id.clone(),
                panel_id: panel.id.clone(),
            },
            title: panel.title.clone().into(),
            session,
            shown: None,
            failure: None,
            fields: HashMap::new(),
            model_fields: HashMap::new(),
            documents: HashMap::new(),
            typing: None,
            visible: false,
            scroll: ScrollHandle::new(),
        }
    }

    pub fn set_title(&mut self, title: &str, cx: &mut Context<Self>) {
        if self.title != title {
            self.title = title.to_owned().into();
            cx.notify();
        }
    }

    /// The panel has this revision on the server.
    pub fn changed(&mut self, revision: u64, cx: &mut Context<Self>) {
        self.session.noticed(revision);
        self.exchange(cx);
    }

    /// Reads the panel again.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.session.refresh();
        self.exchange(cx);
    }

    fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.visible = visible;
        self.exchange(cx);
    }

    // ---------- the exchange ----------

    /// Sends the next request, unless one is on its way. A hidden panel waits.
    fn exchange(&mut self, cx: &mut Context<Self>) {
        if !self.visible {
            return;
        }
        let Some(request) = self.session.next() else {
            return;
        };
        let (client, panel) = (self.client.clone(), self.panel.clone());
        cx.spawn(async move |this, cx| {
            let answer = match request {
                Request::Get => client.request::<ExtensionsPanelsGet>(&panel).await,
                Request::Event { key, event, values } => {
                    let params = ExtensionsPanelsEventParams {
                        panel,
                        key,
                        event,
                        values,
                    };
                    client.request::<ExtensionsPanelsEvent>(&params).await
                }
            };
            let _ = this.update(cx, |this, cx| this.answered(answer, cx));
        })
        .detach();
    }

    fn answered(&mut self, answer: Result<Shown, ClientError>, cx: &mut Context<Self>) {
        match answer {
            Ok(shown) => {
                self.session.answered(Some(shown.revision));
                self.failure = None;
                // A failed `render` keeps the last picture under its message.
                let last = self.shown.take().and_then(|shown| shown.tree);
                self.shown = Some(Shown {
                    tree: shown.tree.or(last),
                    ..shown
                });
                self.sync(cx);
            }
            Err(error) => {
                self.session.answered(None);
                self.failure = Some(message(error));
            }
        }
        cx.notify();
        self.exchange(cx);
    }

    fn restart(&mut self, cx: &mut Context<Self>) {
        let (client, panel) = (self.client.clone(), self.panel.clone());
        cx.spawn(async move |this, cx| {
            let answer = client.request::<ExtensionsPanelsRestart>(&panel).await;
            let _ = this.update(cx, |this, cx| {
                this.session = Session::default();
                this.answered(answer, cx);
            });
        })
        .detach();
    }

    /// Reports the changed fields, and `event` after them.
    fn send(&mut self, key: &str, event: PanelEventKind, cx: &mut Context<Self>) {
        self.typing = None;
        self.session.event(key, event);
        self.exchange(cx);
        cx.notify();
    }

    fn change(&mut self, key: &str, bind: &str, value: Value, cx: &mut Context<Self>) {
        self.session.change(key, bind, value);
        self.typing = None;
        self.exchange(cx);
        cx.notify();
    }

    // ---------- editors and documents ----------

    /// One editor per text field and one document per Markdown component.
    fn sync(&mut self, cx: &mut Context<Self>) {
        let Some(tree) = self.shown.as_ref().and_then(|shown| shown.tree.clone()) else {
            return;
        };
        let mut seen = HashSet::new();
        self.sync_node(&tree, &mut seen, cx);
        self.fields.retain(|key, _| seen.contains(key));
        self.model_fields.retain(|key, _| seen.contains(key));
        self.documents.retain(|key, _| seen.contains(key));
    }

    fn sync_node(&mut self, node: &PanelNode, seen: &mut HashSet<String>, cx: &mut Context<Self>) {
        match node {
            PanelNode::Column { children, .. } | PanelNode::Row { children, .. } => {
                for child in children {
                    self.sync_node(child, seen, cx);
                }
            }
            PanelNode::Markdown { key, text } => {
                seen.insert(key.clone());
                let document = self.documents.entry(key.clone());
                document
                    .and_modify(|document| {
                        document.update(text, false);
                    })
                    .or_insert_with(|| MarkdownDoc::new(text, false));
            }
            PanelNode::Input {
                key,
                bind,
                value,
                label,
                placeholder,
            } => {
                seen.insert(key.clone());
                self.sync_field(key, bind, value, (label, placeholder), true, cx);
            }
            PanelNode::Textarea {
                key,
                bind,
                value,
                label,
                placeholder,
                ..
            } => {
                seen.insert(key.clone());
                self.sync_field(key, bind, value, (label, placeholder), false, cx);
            }
            PanelNode::Model {
                key,
                bind,
                value,
                label,
                models,
            } => {
                seen.insert(key.clone());
                let scoped = *models != Some(PanelModels::All);
                self.sync_model(key, bind, value.as_ref(), label, scoped, cx);
            }
            _ => {}
        }
    }

    fn sync_model(
        &mut self,
        key: &str,
        bind: &str,
        value: Option<&PanelModel>,
        label: &Option<String>,
        scoped: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(models) = self.models.clone() else {
            return;
        };
        if !self.model_fields.contains_key(key) {
            let project = self.panel.project_id.clone();
            let name = label.clone().unwrap_or_else(|| "Model".into());
            let field = cx.new(|cx| ModelField::new(models, project, name, cx));
            let changes = cx.subscribe(&field, {
                let (key, bind) = (key.to_owned(), bind.to_owned());
                move |this, _, ModelChosen(choice), cx| {
                    let value = choice.as_ref().map_or(Value::Null, |choice| {
                        let mut value = choice.model.to_json();
                        if let Some(level) = choice.level {
                            value["reasoningLevel"] = level.key().into();
                        }
                        value
                    });
                    this.change(&key, &bind, value, cx)
                }
            });
            self.model_fields.insert(key.to_owned(), (field, changes));
        }
        let changed = self.session.local(bind).is_some();
        let choice = value.map(|value| ModelChoice {
            model: ModelRef {
                provider: value.provider.clone(),
                model_id: value.model_id.clone(),
            },
            level: (value.reasoning_level).and_then(|l| ThinkingLevel::from_key(l.as_str())),
        });
        self.model_fields[key].0.update(cx, |field, cx| {
            field.set_scoped(scoped, cx);
            if !changed {
                field.set_choice(choice, cx);
            }
        });
    }

    fn sync_field(
        &mut self,
        key: &str,
        bind: &str,
        value: &str,
        (label, placeholder): (&Option<String>, &Option<String>),
        single_line: bool,
        cx: &mut Context<Self>,
    ) {
        // What the user typed since is newer than the answer.
        let typed = self.session.local(bind).is_some();
        if let Some(field) = self.fields.get_mut(key) {
            field.bind = bind.to_owned();
            if !typed && field.area.read(cx).text() != value {
                let value = value.to_owned();
                field
                    .area
                    .update(cx, |area, cx| area.load_document(value, cx));
            }
            return;
        }
        let name = label.as_ref().or(placeholder.as_ref()).cloned();
        let area = cx.new(|cx| {
            let mut area = TextArea::new(cx)
                .accessible_name(name.unwrap_or_else(|| bind.to_owned()))
                .placeholder(placeholder.clone().unwrap_or_default())
                .single_line(single_line)
                .tab_stop();
            area.load_document(value, cx);
            area
        });
        let changes = cx.subscribe(&area, {
            let key = key.to_owned();
            move |this, area, event, cx| match event {
                TextAreaEvent::Changed => this.typed(&key, area.read(cx).text().to_owned(), cx),
                TextAreaEvent::Submit => this.send(&key, PanelEventKind::Submit, cx),
                _ => {}
            }
        });
        let field = Field {
            bind: bind.to_owned(),
            area,
            _changes: changes,
        };
        self.fields.insert(key.to_owned(), field);
    }

    /// The value the server has for a text field.
    fn known(&self, key: &str) -> Option<&str> {
        fn find<'a>(node: &'a PanelNode, wanted: &str) -> Option<&'a str> {
            match node {
                PanelNode::Column { children, .. } | PanelNode::Row { children, .. } => {
                    children.iter().find_map(|child| find(child, wanted))
                }
                PanelNode::Input { key, value, .. } | PanelNode::Textarea { key, value, .. } => {
                    (key == wanted).then_some(value.as_str())
                }
                _ => None,
            }
        }
        find(self.shown.as_ref()?.tree.as_ref()?, key)
    }

    fn typed(&mut self, key: &str, text: String, cx: &mut Context<Self>) {
        let Some(bind) = self.fields.get(key).map(|field| field.bind.clone()) else {
            return;
        };
        // Also reported when an answer loads the text.
        if self.session.local(&bind).is_none() && self.known(key) == Some(text.as_str()) {
            return;
        }
        self.session.change(key, &bind, text.into());
        self.typing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TYPING_PAUSE).await;
            let _ = this.update(cx, |this, cx| this.exchange(cx));
        }));
    }

    // ---------- drawing ----------

    fn id(&self, key: &str) -> SharedString {
        let panel = &self.panel;
        format!("ext/{}/{}/{key}", panel.extension_id, panel.panel_id).into()
    }

    /// What a choice shows: the user's own click before the server's answer.
    fn choice(&self, bind: &str, value: &str) -> SharedString {
        let local = self.session.local(bind).and_then(Value::as_str);
        local.unwrap_or(value).to_owned().into()
    }

    fn node(&self, node: &PanelNode, cx: &mut Context<Self>) -> AnyElement {
        match node {
            PanelNode::Column { children, .. } => v_flex()
                .w_full()
                .min_w_0()
                .gap_2()
                .children(children.iter().map(|child| self.node(child, cx)))
                .into_any_element(),
            PanelNode::Row { children, .. } => h_flex()
                .w_full()
                .min_w_0()
                .flex_wrap()
                .gap_2()
                .children(children.iter().map(|child| self.node(child, cx)))
                .into_any_element(),
            PanelNode::Text {
                text, role, tone, ..
            } => {
                let label = Label::new(text.clone());
                let (label, color) = match role.unwrap_or(PanelTextRole::Body) {
                    PanelTextRole::Body => (label, TextColor::Default),
                    PanelTextRole::Caption => (label.role(TextRole::Caption), TextColor::Muted),
                    PanelTextRole::Heading => (label.role(TextRole::Heading), TextColor::Default),
                };
                let color = tone.map_or(color, |tone| tone_of(tone).into());
                div().min_w_0().child(label.color(color)).into_any_element()
            }
            PanelNode::Markdown { key, .. } => div()
                .w_full()
                .min_w_0()
                .children(self.documents.get(key).map(|document| document.render(cx)))
                .into_any_element(),
            PanelNode::Button {
                key,
                label,
                icon,
                style,
                disabled,
                busy,
            } => {
                let style = match style.unwrap_or(PanelButtonStyle::Filled) {
                    PanelButtonStyle::Filled => ButtonStyle::Solid,
                    PanelButtonStyle::Outlined => ButtonStyle::Outlined,
                    PanelButtonStyle::Subtle => ButtonStyle::Ghost,
                };
                let event_key = key.clone();
                h_flex()
                    .gap_2()
                    .child(
                        Button::new(self.id(key), label.clone())
                            .style(style)
                            .size(ControlSize::Small)
                            .when_some(icon.as_deref(), |button, icon| button.icon(icon_of(icon)))
                            .disabled(*disabled || *busy)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.send(&event_key, PanelEventKind::Click, cx)
                            })),
                    )
                    .when(*busy, |el| el.child(Spinner::new()))
                    .into_any_element()
            }
            PanelNode::IconButton {
                key,
                label,
                icon,
                disabled,
            } => {
                let event_key = key.clone();
                IconButton::new(self.id(key), icon_of(icon), label.clone())
                    .tooltip(None)
                    .disabled(*disabled)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.send(&event_key, PanelEventKind::Click, cx)
                    }))
                    .into_any_element()
            }
            PanelNode::Copy { key, text } => {
                CopyButton::new(self.id(key), text.clone()).into_any_element()
            }
            PanelNode::Input { key, label, .. } => self.field(key, label, 1., 1.),
            PanelNode::Textarea {
                key, label, lines, ..
            } => {
                let lines = lines.unwrap_or(4) as f32;
                self.field(key, label, lines, lines)
            }
            PanelNode::Select {
                key,
                bind,
                value,
                label,
                options,
            } => {
                let (event_key, name) = (key.clone(), bind.clone());
                let options = options.iter().map(pair).collect();
                Select::new(
                    self.id(key),
                    label.clone(),
                    options,
                    self.choice(bind, value),
                )
                .on_change(self.on_choice(event_key, name, cx))
                .into_any_element()
            }
            PanelNode::Segmented {
                key,
                bind,
                value,
                label,
                options,
            } => {
                let (event_key, name) = (key.clone(), bind.clone());
                let options = options.iter().map(pair);
                SegmentedControl::new(self.id(key), label.clone())
                    .options(options.map(|(value, label)| SegmentOption::new(value, label)))
                    .selected(Some(self.choice(bind, value)))
                    .on_select(self.on_choice(event_key, name, cx))
                    .into_any_element()
            }
            PanelNode::Model { key, label, .. } => labelled(
                label,
                self.model_fields.get(key).map(|(field, _)| field.clone()),
            ),
            PanelNode::Switch {
                key,
                bind,
                value,
                label,
                description,
            } => {
                let on = self.session.local(bind).and_then(Value::as_bool);
                let (event_key, name, this) = (key.clone(), bind.clone(), cx.weak_entity());
                Switch::new(self.id(key), label.clone(), on.unwrap_or(*value))
                    .when_some(description.clone(), |switch, text| switch.description(text))
                    .on_toggle(move |on, _, cx| {
                        let _ = this
                            .update(cx, |this, cx| this.change(&event_key, &name, on.into(), cx));
                    })
                    .into_any_element()
            }
            PanelNode::Callout {
                key,
                title,
                text,
                tone,
            } => {
                let tone = tone_of(tone.unwrap_or(PanelTone::Neutral));
                Callout::new(self.id(key), tone, title.clone())
                    .when_some(text.clone(), |callout, text| callout.text(text))
                    .into_any_element()
            }
            PanelNode::Empty {
                title, text, icon, ..
            } => EmptyState::new(title.clone(), text.clone().unwrap_or_default())
                .when_some(icon.as_deref(), |empty, icon| empty.icon(icon_of(icon)))
                .into_any_element(),
            PanelNode::Spinner { label, .. } => h_flex()
                .gap_2()
                .child(Spinner::new())
                .children(
                    label
                        .clone()
                        .map(|label| Label::new(label).color(TextColor::Muted)),
                )
                .into_any_element(),
        }
    }

    fn field(&self, key: &str, label: &Option<String>, min: f32, max: f32) -> AnyElement {
        let Some(field) = self.fields.get(key) else {
            return div().into_any_element();
        };
        let input = TextInput::new(&field.area).min_lines(min).max_lines(max);
        labelled(label, Some(input))
    }

    fn on_choice(
        &self,
        key: String,
        bind: String,
        cx: &mut Context<Self>,
    ) -> impl Fn(&SharedString, &mut Window, &mut App) + 'static {
        let this = cx.weak_entity();
        move |value, _, cx| {
            let value = Value::String(value.to_string());
            let _ = this.update(cx, |this, cx| this.change(&key, &bind, value, cx));
        }
    }

    fn problem(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let error = self.shown.as_ref().and_then(|shown| shown.error.clone());
        let text = self.failure.clone().or(error.map(SharedString::from))?;
        let restart = Button::new(self.id("restart"), "Restart")
            .style(ButtonStyle::Outlined)
            .size(ControlSize::Small)
            .on_click(cx.listener(|this, _, _, cx| this.restart(cx)));
        Some(
            Callout::new(
                self.id("problem"),
                Tone::Destructive,
                "The extension has a problem",
            )
            .text(text)
            .below(h_flex().pt_2().child(restart))
            .into_any_element(),
        )
    }
}

/// The label is above the control, not beside it as in a form: docks are narrow.
fn labelled(label: &Option<String>, control: Option<impl IntoElement>) -> AnyElement {
    let label = label.clone().map(|label| {
        Label::new(label)
            .role(TextRole::Caption)
            .color(TextColor::Muted)
    });
    v_flex()
        .w_full()
        .min_w_0()
        .gap_1()
        .children(label)
        .children(control)
        .into_any_element()
}

fn pair(option: &PanelOption) -> (SharedString, SharedString) {
    (option.value.clone().into(), option.label.clone().into())
}

fn tone_of(tone: PanelTone) -> Tone {
    match tone {
        PanelTone::Neutral => Tone::Neutral,
        PanelTone::Brand => Tone::Brand,
        PanelTone::Info => Tone::Info,
        PanelTone::Success => Tone::Success,
        PanelTone::Warning => Tone::Warning,
        PanelTone::Destructive => Tone::Destructive,
    }
}

fn icon_of(name: &str) -> IconName {
    IconName::named(name).unwrap_or(IconName::Blocks)
}

impl Render for ExtensionPanelView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let problem = self.problem(cx);
        let tree = self.shown.as_ref().and_then(|shown| shown.tree.clone());
        let loading = tree.is_none() && problem.is_none();
        let content = v_flex()
            .id("extension-panel")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .gap_2()
            .pt_1()
            .pb(PANEL_BODY_BOTTOM_PADDING)
            .children(problem)
            .children(tree.map(|tree| self.node(&tree, cx)))
            .when(loading, |el| {
                el.items_center().justify_center().child(Spinner::new())
            });
        v_flex()
            .size_full()
            .child(PanelHeader::new(self.title.clone()))
            .child(panel_scroll_body(
                "extension-panel-scrollbar",
                &self.scroll,
                content,
            ))
    }
}

/// The panel as the docks hold it.
pub struct ExtensionPanelHandle {
    id: SharedString,
    icon: IconName,
    view: Entity<ExtensionPanelView>,
}

impl ExtensionPanelHandle {
    pub fn new(panel: &ExtensionPanel, view: Entity<ExtensionPanelView>) -> Self {
        Self {
            id: format!("{EXTENSION_PANEL}{}/{}", panel.extension_id, panel.id).into(),
            icon: panel.icon.as_deref().map_or(IconName::Blocks, icon_of),
            view,
        }
    }
}

impl PanelHandle for ExtensionPanelHandle {
    fn id(&self) -> SharedString {
        self.id.clone()
    }

    fn icon(&self) -> IconName {
        self.icon
    }

    fn default_side(&self) -> DockSide {
        DockSide::Right
    }

    fn title(&self, cx: &App) -> SharedString {
        self.view.read(cx).title.clone()
    }

    fn badge(&self, _cx: &App) -> bool {
        false
    }

    fn set_visible(&self, visible: bool, cx: &mut App) {
        self.view
            .update(cx, |view, cx| view.set_visible(visible, cx));
    }

    fn view(&self) -> AnyView {
        self.view.clone().into()
    }
}
