//! Settings › Read aloud (the web's `ReadAloudSettings`).

use gpui::{
    AnyElement, AppContext as _, Context, Entity, EventEmitter, IntoElement, ParentElement,
    SharedString, Styled, Subscription, Window, div, rems,
};
use nerve_ui::components::{
    Button, ButtonStyle, Callout, EmptyState, FieldRow, IconButton, PageItem, PageList, RowText,
    Select, SettingsSection, Switch, ToggleRow,
};
use nerve_ui::prelude::*;
use nerve_ui::theme::Tone;
use serde_json::{Value, json};

use super::catalog::{Catalog, Feature};
use super::model;
use super::view::{PackRow, engine_line, error_callouts};
use crate::read_aloud::{self, Content, Source, SpeechPlayer};
use crate::settings::page::{PageContext, PageEvent, PageHeader, PageLayout, SettingsPage};
use crate::settings::store::{SettingsStore, settings_store};

const VOICE_PREVIEW_TEXT: &str = "Hello! This is how I sound when I read a reply aloud.";

pub struct ReadAloudPage {
    store: Entity<SettingsStore>,
    catalog: Entity<Catalog>,
    player: Option<Entity<SpeechPlayer>>,
    /// The voice preview is speaking.
    previewing: bool,
    _subscriptions: [Subscription; 2],
    _player: Option<Subscription>,
}

impl EventEmitter<PageEvent> for ReadAloudPage {}

fn is_previewing(player: &SpeechPlayer) -> bool {
    player.source() == Some(&Source::VoicePreview)
}

impl ReadAloudPage {
    pub fn new(ctx: PageContext, _window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hub = ctx.documents.read(cx).hub().clone();
        let api = ctx.documents.read(cx).api();
        let store = settings_store(&hub, cx);
        let catalog = cx.new({
            let store = store.clone();
            |cx| Catalog::new(Feature::ReadAloud, &hub, api, store, cx)
        });
        let subscriptions = [
            cx.observe(&store, |this, _, cx| {
                this.follow_packs(cx);
                cx.notify();
            }),
            cx.observe(&catalog, |this, _, cx| {
                this.follow_packs(cx);
                cx.notify();
            }),
        ];
        let player = read_aloud::player(cx);
        cx.on_release(|this, cx| {
            this.stop_preview(cx);
        })
        .detach();
        Self {
            previewing: player.as_ref().is_some_and(|p| is_previewing(p.read(cx))),
            store,
            catalog,
            _player: player.as_ref().map(|p| {
                cx.observe(p, |this, player, cx| {
                    let previewing = is_previewing(player.read(cx));
                    if this.previewing != previewing {
                        this.previewing = previewing;
                        cx.notify();
                    }
                })
            }),
            player,
            _subscriptions: subscriptions,
        }
    }

    /// Stops the voice preview; returns whether it was speaking.
    fn stop_preview(&self, cx: &mut gpui::App) -> bool {
        self.player
            .as_ref()
            .is_some_and(|p| p.update(cx, |p, cx| p.stop_reading(&Source::VoicePreview, cx)))
    }

    fn settings(&self, cx: &gpui::App) -> Option<Value> {
        self.store.read(cx).draft().map(|d| d["speech"].clone())
    }

    /// A newly installed model becomes the engine; a removed or unknown one
    /// stops being it.
    fn follow_packs(&mut self, cx: &mut Context<Self>) {
        let Some(speech) = self.settings(cx) else {
            return;
        };
        let catalog = self.catalog.read(cx);
        if catalog.loading {
            return;
        }
        if let Some(engine) = model::engine_after_change(&speech["engine"], &catalog.packs) {
            self.catalog
                .update(cx, |c, cx| c.save(json!({ "engine": engine }), cx));
        }
    }

    /// Speaks a sample in the chosen voice, or stops it.
    fn preview_button(&self, installed: bool, active: bool) -> Option<IconButton> {
        let player = self.player.clone()?;
        let playing = self.previewing;
        let label = match (installed, active, playing) {
            (false, ..) => "Download the model to preview voices",
            (_, false, _) => "Turn on read aloud to preview voices",
            (.., true) => "Stop preview",
            _ => "Preview voice",
        };
        let icon = if playing {
            IconName::Square
        } else {
            IconName::Play
        };
        Some(
            IconButton::new("read-aloud-preview", icon, label)
                .tooltip(None)
                .disabled(!active)
                .on_click(move |_, _, cx| {
                    player.update(cx, |player, cx| {
                        if !player.stop_reading(&Source::VoicePreview, cx) {
                            let text = Content::Plain(VOICE_PREVIEW_TEXT.into());
                            player.read(Source::VoicePreview, text, cx);
                        }
                    })
                }),
        )
    }

    fn select(
        &self,
        id: &'static str,
        label: &'static str,
        options: Vec<(SharedString, SharedString)>,
        selected: String,
        patch: impl Fn(&str) -> Value + 'static,
    ) -> Select {
        let catalog = self.catalog.clone();
        Select::new(id, label, options, selected)
            .full_width()
            .on_change(move |next, _, cx| {
                let patch = patch(next);
                catalog.update(cx, |c, cx| c.save(patch, cx));
            })
    }
}

impl SettingsPage for ReadAloudPage {
    fn header(
        &mut self,
        _item: Option<&str>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageHeader {
        let Some(speech) = self.settings(cx) else {
            return PageHeader::default();
        };
        let catalog = self.catalog.read(cx);
        let pack = model::speech_pack(&speech, &catalog.packs);
        let status = pack.map_or("", |p| model::text(p, "status"));
        let on = speech["enabled"] == true && matches!(status, "installed" | "downloading");
        let entity = self.catalog.clone();
        let switch = Switch::new("read-aloud-enabled", "Read aloud", on)
            .hide_label()
            .disabled(status != "installed")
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
        let Some(speech) = self.settings(cx) else {
            return vec![("", EmptyState::new("Loading…", "").into_any_element())];
        };
        let mut blocks = error_callouts(&self.catalog, cx);
        let entity = self.catalog.clone();
        let catalog = self.catalog.read(cx);
        let packs = catalog.packs.clone();
        let loading = catalog.loading;
        let downloading = catalog.downloading();
        let status = catalog.status.clone().unwrap_or(Value::Null);
        let pack = model::speech_pack(&speech, &packs);
        let pack_status = pack.map_or("", |p| model::text(p, "status"));
        let installed = pack_status == "installed";
        let active = installed && speech["enabled"] == true;

        if let Some(pack) = pack
            && matches!(pack_status, "not_installed" | "failed")
        {
            let id = model::text(pack, "id").to_string();
            let entity = entity.clone();
            let callout = Callout::new(
                "read-aloud-download",
                Tone::Info,
                "Download the speech model to turn read aloud on.",
            )
            .icon(IconName::Download)
            .action(
                Button::new("read-aloud-download-model", "Download")
                    .style(ButtonStyle::Outlined)
                    .disabled(downloading)
                    .on_click(move |_, _, cx| entity.update(cx, |c, cx| c.download(&id, cx))),
            );
            blocks.push(("", callout.into_any_element()));
        }

        let rows: Vec<PageItem> = model::of_kind(&packs, "speech-model")
            .map(|pack| {
                let id = model::text(pack, "id").to_string();
                let name = model::text(pack, "title").to_string();
                let item = PageItem::new(SharedString::from(format!("speech-{id}")), name.clone())
                    .icon(IconName::AudioLines)
                    .muted(!matches!(
                        model::text(pack, "status"),
                        "installed" | "failed"
                    ))
                    .no_chevron();
                PackRow {
                    pack,
                    name,
                    summary: model::speech_summary(pack),
                    // The web turns read aloud off with the model.
                    turn_off: true,
                    delete_note: "Read aloud turns off. ",
                    extra: None,
                }
                .render(&entity, item, cx)
            })
            .collect();
        let list = if loading {
            EmptyState::new("Loading…", "").card().into_any_element()
        } else if rows.is_empty() {
            EmptyState::new("This version of Nerve offers no speech models.", "")
                .card()
                .into_any_element()
        } else {
            PageList::new("speech-models", "Speech models")
                .rows(rows)
                .into_any_element()
        };
        let muted = cx.theme().colors.text.muted;
        let footer = active.then(|| {
            div()
                .text_role(TextRole::Caption)
                .text_color(muted)
                .child(engine_line(
                    &entity,
                    model::speech_line(&status),
                    status["state"] == "ready",
                ))
        });
        let section = SettingsSection::new("read-aloud-model", "Model")
            .description("Runs on this computer; nothing is sent anywhere.")
            .bare()
            .row(div().v_flex().gap_1p5().child(list).children(footer));
        blocks.push(("model", section.into_any_element()));

        let choices = model::voice_choices(pack);
        let voice = model::effective_voice(&speech, pack).unwrap_or_default();
        let empty = choices.is_empty();
        let mut voices = self
            .select(
                "read-aloud-voice",
                "Voice",
                choices
                    .iter()
                    .map(|c| (c.0.clone().into(), c.1.clone().into()))
                    .collect(),
                voice,
                |id| json!({ "voice": id }),
            )
            .disabled(empty);
        for (id, _, detail) in &choices {
            voices = voices.detail(id.clone(), detail.clone());
        }
        let speed = speech["speed"].as_f64().unwrap_or(1.);
        let speeds = self.select(
            "read-aloud-speed",
            "Speed",
            model::SPEEDS
                .map(|s| (format!("{s}").into(), format!("{s}×").into()))
                .to_vec(),
            format!("{speed}"),
            |value| json!({ "speed": value.parse::<f64>().unwrap_or(1.) }),
        );
        let entity = self.catalog.clone();
        let highlight = ToggleRow::new(
            RowText::new("Highlight while reading").description("Marks the sentence being read."),
            Switch::new(
                "read-aloud-highlight",
                "Highlight while reading",
                speech["highlight"] == true,
            )
            .on_toggle(move |next, _, cx| {
                entity.update(cx, |c, cx| c.save(json!({ "highlight": next }), cx))
            }),
        );
        let playback = SettingsSection::new("read-aloud-playback", "Playback")
            .description("How reading sounds.")
            .info("Use the speaker button under a reply or at the bottom of a Markdown preview, or right-click either.")
            .divided()
            .row(
                FieldRow::new(RowText::new("Voice")).control(
                    div()
                        .h_flex()
                        .gap_1()
                        .child(div().w(rems(14.)).child(voices))
                        .children(self.preview_button(installed, active)),
                ),
            )
            .row(
                FieldRow::new(RowText::new("Speed")).control(div().w(rems(14.)).child(speeds)),
            )
            .row(highlight);
        blocks.push(("playback", playback.into_any_element()));
        blocks
    }

    fn ready(&self, cx: &gpui::App) -> bool {
        self.store.read(cx).draft().is_some() && !self.catalog.read(cx).loading
    }
}
