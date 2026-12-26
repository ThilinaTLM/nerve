//! Settings › Dictation (the web's `DictationSettingsPage`): the feature
//! switch, the model list with downloads and the hints.

use gpui::{
    AnyElement, AppContext as _, Context, Entity, EventEmitter, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use nerve_ui::components::{
    Button, ButtonStyle, Callout, EmptyState, FieldRow, GroupLabel, PageItem, PageList, Radio,
    RowText, SettingsSection, Switch, TextInput, Tooltip,
};
use nerve_ui::prelude::*;
use nerve_ui::theme::Tone;
use nerve_ui::{TextArea, TextAreaEvent};
use serde_json::{Value, json};

use super::catalog::{Catalog, Feature};
use super::model::{self, Notice};
use super::view::{PackRow, engine_line, error_callouts};
use crate::settings::page::{PageContext, PageEvent, PageHeader, PageLayout, SettingsPage};
use crate::settings::store::{SettingsStore, settings_store};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hint {
    Languages,
    Vocabulary,
}

impl Hint {
    fn key(self) -> &'static str {
        match self {
            Self::Languages => "languages",
            Self::Vocabulary => "vocabulary",
        }
    }
}

struct Field {
    input: Entity<TextArea>,
    error: Option<String>,
    /// Typed since the last save, so the settings must not replace it.
    edited: bool,
}

pub struct DictationPage {
    store: Entity<SettingsStore>,
    catalog: Entity<Catalog>,
    languages: Field,
    vocabulary: Field,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PageEvent> for DictationPage {}

fn saved_lines(values: &Value) -> String {
    values
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join("\n")
}

fn model_row(
    id: &str,
    title: &str,
    chosen: bool,
    disabled: bool,
    choose: Option<Value>,
    catalog: &Entity<Catalog>,
) -> PageItem {
    let item = PageItem::new(SharedString::from(id.to_string()), title.to_string())
        .leading(Radio::new(chosen).disabled(disabled))
        .no_chevron();
    let Some(choice) = choose else {
        return item;
    };
    let catalog = catalog.clone();
    let label = if chosen {
        format!("{title}, chosen")
    } else {
        format!("Use {title}")
    };
    item.on_open(label, move |_, cx| {
        if !chosen {
            let choice = choice.clone();
            catalog.update(cx, |c, cx| c.save(json!({ "model": choice }), cx));
        }
    })
}

impl DictationPage {
    pub fn new(ctx: PageContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hub = ctx.documents.read(cx).hub().clone();
        let api = ctx.documents.read(cx).api();
        let store = settings_store(&hub, cx);
        let catalog = cx.new({
            let store = store.clone();
            |cx| Catalog::new(Feature::Dictation, &hub, api, store, cx)
        });
        let mut subscriptions = vec![
            cx.observe_in(&store, window, |this, _, window, cx| {
                this.sync(window, cx);
                cx.notify();
            }),
            cx.observe(&catalog, |_, _, cx| cx.notify()),
        ];
        let mut field = |hint: Hint, placeholder: &'static str| {
            let input = cx.new(|cx| {
                TextArea::new(cx)
                    .placeholder(placeholder)
                    .accessible_name(match hint {
                        Hint::Languages => "Expected transcription languages",
                        Hint::Vocabulary => "Custom transcription vocabulary",
                    })
            });
            subscriptions.push(cx.subscribe_in(
                &input,
                window,
                move |this: &mut Self, input, event, window, cx| {
                    // Setting the text from the settings is not typing.
                    let typing =
                        gpui::Focusable::focus_handle(input.read(cx), cx).is_focused(window);
                    if typing && matches!(event, TextAreaEvent::Changed) {
                        let field = this.field(hint);
                        field.edited = true;
                        if field.error.take().is_some() {
                            cx.notify();
                        }
                    }
                },
            ));
            let focus = gpui::Focusable::focus_handle(input.read(cx), cx);
            subscriptions.push(cx.on_blur(&focus, window, move |this, window, cx| {
                this.commit(hint, window, cx)
            }));
            Field {
                input,
                error: None,
                edited: false,
            }
        };
        let languages = field(Hint::Languages, "en\nfr\nzh-tw");
        let vocabulary = field(Hint::Vocabulary, "Nerve\nCodex CLI\nSvelte");
        let mut this = Self {
            store,
            catalog,
            languages,
            vocabulary,
            _subscriptions: subscriptions,
        };
        this.sync(window, cx);
        this
    }

    fn field(&mut self, hint: Hint) -> &mut Field {
        match hint {
            Hint::Languages => &mut self.languages,
            Hint::Vocabulary => &mut self.vocabulary,
        }
    }

    fn settings(&self, cx: &gpui::App) -> Option<Value> {
        self.store
            .read(cx)
            .draft()
            .map(|d| d["transcription"].clone())
    }

    /// Fills the fields the user is not editing.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(settings) = self.settings(cx) else {
            return;
        };
        for hint in [Hint::Languages, Hint::Vocabulary] {
            let field = self.field(hint);
            let input = field.input.clone();
            if field.edited || gpui::Focusable::focus_handle(input.read(cx), cx).is_focused(window)
            {
                continue;
            }
            let saved = saved_lines(&settings[hint.key()]);
            if input.read(cx).text() != saved {
                input.update(cx, |input, cx| input.load_document(saved, cx));
            }
        }
    }

    /// Checks and saves a hint field when it is left.
    fn commit(&mut self, hint: Hint, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.field(hint).input.read(cx).text().to_string();
        let parsed = match hint {
            Hint::Languages => model::parse_languages(&typed),
            Hint::Vocabulary => model::parse_vocabulary(&typed),
        };
        let values = match parsed {
            Ok(values) => values,
            Err(error) => {
                self.field(hint).error = Some(error);
                cx.notify();
                return;
            }
        };
        let field = self.field(hint);
        field.error = None;
        field.edited = false;
        let changed = self
            .settings(cx)
            .is_some_and(|s| saved_lines(&s[hint.key()]) != values.join("\n"));
        if changed {
            self.catalog
                .update(cx, |c, cx| c.save(json!({ hint.key(): values }), cx));
        }
        self.sync(window, cx);
        cx.notify();
    }

    fn hint_row(
        &mut self,
        hint: Hint,
        label: &'static str,
        description: &'static str,
        about: &'static str,
        warning: Option<String>,
    ) -> AnyElement {
        let field = self.field(hint);
        let info = div()
            .id(SharedString::from(format!("about-{}", hint.key())))
            .role(gpui::Role::Image)
            .aria_label(SharedString::from(format!("About {label}")))
            .tab_index(0)
            .child(Icon::new(IconName::Info).size(IconSize::Small))
            .tooltip(Tooltip::text(about));
        let input = TextInput::new(&field.input)
            .min_lines(4.)
            .max_lines(12.)
            .error(field.error.clone());
        let callout = warning
            .filter(|_| field.error.is_none())
            .map(|text| Callout::new("uncovered-languages", Tone::Warning, text));
        FieldRow::new(RowText::new(label).description(description).mark(info))
            .stacked(true)
            .control(
                div()
                    .w_full()
                    .v_flex()
                    .gap_1p5()
                    .child(input)
                    .children(callout),
            )
            .into_any_element()
    }
}

impl SettingsPage for DictationPage {
    fn header(
        &mut self,
        _item: Option<&str>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageHeader {
        let Some(settings) = self.settings(cx) else {
            return PageHeader::default();
        };
        let catalog = self.catalog.read(cx);
        let status = catalog.status.clone().unwrap_or(Value::Null);
        let chosen = model::effective_model(&settings["model"], &status);
        let (on, disabled) = model::dictation_switch(
            settings["enabled"] == true,
            chosen,
            &catalog.packs,
            catalog.connected == Some(true),
        );
        let entity = self.catalog.clone();
        let switch = Switch::new("dictation-enabled", "Dictation", on)
            .hide_label()
            .disabled(disabled)
            .on_toggle(move |next, _, cx| {
                entity.update(cx, |c, cx| c.save(json!({ "enabled": next }), cx))
            });
        PageHeader {
            actions: vec![switch.into_any_element()],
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
        let Some(settings) = self.settings(cx) else {
            return vec![("", EmptyState::new("Loading…", "").into_any_element())];
        };
        let mut blocks = error_callouts(&self.catalog, cx);
        let entity = self.catalog.clone();
        let catalog = self.catalog.read(cx);
        let packs = catalog.packs.clone();
        let loading = catalog.loading;
        let connected = catalog.connected;
        let downloading = catalog.downloading();
        let status = catalog.status.clone().unwrap_or(Value::Null);
        let setting = &settings["model"];
        let chosen = model::effective_model(setting, &status).cloned();
        let active = model::local_pack(chosen.as_ref(), &packs).map(|p| p["id"].clone());

        match model::dictation_notice(chosen.as_ref(), &packs, connected) {
            Some(Notice::Connect) => {
                let open = cx.listener(|_, _: &gpui::ClickEvent, _, cx| {
                    cx.emit(PageEvent::Show("providers"))
                });
                let callout = Callout::new(
                    "dictation-connect",
                    Tone::Warning,
                    "Connect ChatGPT to use its models.",
                )
                .icon(IconName::KeyRound)
                .action(
                    Button::new("dictation-providers", "Open Providers")
                        .style(ButtonStyle::Outlined)
                        .on_click(open),
                );
                blocks.push(("", callout.into_any_element()));
            }
            Some(Notice::Download(pack)) => {
                let id = model::text(pack, "id").to_string();
                let entity = entity.clone();
                let callout = Callout::new(
                    "dictation-download",
                    Tone::Info,
                    format!("Download {} to turn dictation on.", model::local_name(pack)),
                )
                .icon(IconName::Download)
                .action(
                    Button::new("dictation-download-model", "Download")
                        .style(ButtonStyle::Outlined)
                        .disabled(downloading)
                        .on_click(move |_, _, cx| entity.update(cx, |c, cx| c.download(&id, cx))),
                );
                blocks.push(("", callout.into_any_element()));
            }
            Some(Notice::Unsupported(text)) => {
                let callout = Callout::new("dictation-unsupported", Tone::Warning, text)
                    .icon(IconName::CircleSlash);
                blocks.push(("", callout.into_any_element()));
            }
            None => {}
        }

        let automatic = PageList::new("dictation-automatic", "Automatic").row({
            let item = PageItem::new("model-auto", "Automatic")
                .leading(Radio::new(setting.is_null()))
                .no_chevron()
                .summary(model::automatic_summary(setting, &status, &packs));
            let entity = entity.clone();
            let on = setting.is_null();
            item.on_open(
                if on {
                    "Automatic, chosen"
                } else {
                    "Use Automatic"
                },
                move |_, cx| {
                    if !on {
                        entity.update(cx, |c, cx| c.save(json!({ "model": null }), cx));
                    }
                },
            )
        });
        let chatgpt = PageList::new("dictation-chatgpt", "ChatGPT models").rows(
            model::CHATGPT_MODELS.map(|(id, name, detail)| {
                let value = model::chatgpt(id);
                let on = *setting == value;
                model_row(
                    &format!("model-{id}"),
                    name,
                    on,
                    false,
                    Some(value),
                    &entity,
                )
                .muted(connected == Some(false))
                .summary(detail)
            }),
        );
        let locals: Vec<PageItem> = model::of_kind(&packs, "transcription-model")
            .map(|pack| {
                let id = model::text(pack, "id").to_string();
                let unsupported = pack["status"] == "unsupported";
                let value = model::local(&id);
                let on = *setting == value;
                let in_effect = active.as_ref().is_some_and(|a| a == &pack["id"]);
                let name = model::local_name(pack);
                let summary = [
                    model::languages_label(pack),
                    Some(model::local_summary(pack)),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ");
                let engine =
                    (in_effect && pack["status"] == "installed" && settings["enabled"] == true)
                        .then(|| {
                            let engine = &status["engine"];
                            engine_line(
                                &entity,
                                model::engine_line(engine),
                                engine["state"] == "ready",
                            )
                        });
                let item = model_row(
                    &format!("model-{id}"),
                    &name,
                    on,
                    unsupported,
                    (!unsupported).then_some(value),
                    &entity,
                )
                .muted(unsupported);
                PackRow {
                    pack,
                    name,
                    summary,
                    turn_off: in_effect,
                    delete_note: "Dictation turns off. ",
                    extra: engine,
                }
                .render(&entity, item, cx)
            })
            .collect();
        let muted = cx.theme().colors.text.muted;
        let connection = connected.map(|yes| {
            div()
                .h_flex()
                .gap_1()
                .text_role(TextRole::Caption)
                .text_color(muted)
                .when(yes, |el| {
                    el.child(Icon::new(IconName::Check).size(IconSize::XSmall))
                })
                .child(if yes { "Connected" } else { "Not connected" })
        });
        let local_list = if loading {
            EmptyState::new("Loading…", "").card().into_any_element()
        } else if locals.is_empty() {
            EmptyState::new("This version of Nerve offers no dictation models.", "")
                .card()
                .into_any_element()
        } else {
            PageList::new("dictation-local", "Models on this computer")
                .rows(locals)
                .into_any_element()
        };
        let group =
            |label: AnyElement, list: AnyElement| div().v_flex().gap_1p5().child(label).child(list);
        let section = SettingsSection::new("dictation-model", "Model")
            .description(
                "ChatGPT models send your audio to OpenAI; models on this computer work offline.",
            )
            .bare()
            .row(
                div()
                    .v_flex()
                    .gap_3()
                    .child(automatic)
                    .child(group(
                        div()
                            .h_flex()
                            .justify_between()
                            .gap_3()
                            .child(GroupLabel::new("ChatGPT").icon(IconName::Cloud).flush())
                            .children(connection)
                            .into_any_element(),
                        chatgpt.into_any_element(),
                    ))
                    .child(group(
                        GroupLabel::new("On this computer")
                            .icon(IconName::Monitor)
                            .flush()
                            .into_any_element(),
                        local_list,
                    )),
            );
        blocks.push(("model", section.into_any_element()));

        let local = model::local_pack(chosen.as_ref(), &packs);
        let languages: Vec<String> = settings["languages"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(Into::into))
            .collect();
        let uncovered = model::uncovered(&languages, local);
        let warning = local.filter(|_| !uncovered.is_empty()).map(|pack| {
            format!(
                "{} does not transcribe {}. Choose a model that covers {}.",
                model::local_name(pack),
                uncovered
                    .iter()
                    .map(|c| model::language_name(c))
                    .collect::<Vec<_>>()
                    .join(", "),
                if uncovered.len() == 1 { "it" } else { "them" }
            )
        });
        let hints = SettingsSection::new("dictation-hints", "Hints")
            .description("Help the model recognize what you say.")
            .divided()
            .row(self.hint_row(
                Hint::Languages,
                "Languages",
                "One language code per line, such as en or fr.",
                model::languages_hint(chosen.as_ref()),
                warning,
            ))
            .row(self.hint_row(
                Hint::Vocabulary,
                "Vocabulary",
                "Names and terms you use, one per line.",
                model::vocabulary_hint(chosen.as_ref()),
                None,
            ));
        blocks.push(("hints", hints.into_any_element()));
        blocks
    }

    fn ready(&self, cx: &gpui::App) -> bool {
        self.store.read(cx).draft().is_some() && !self.catalog.read(cx).loading
    }
}
