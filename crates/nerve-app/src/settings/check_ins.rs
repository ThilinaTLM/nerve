//! General › Check-ins: when an agent that waits for background work is woken to look at it.

use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, Focusable as _, IntoElement,
    ParentElement, Styled, Subscription, Window, div, rems,
};
use nerve_ui::components::{
    EmptyState, FieldRow, RowText, SettingsSection, Switch, TextInput, ToggleRow,
};
use nerve_ui::{TextArea, TextAreaEvent};
use serde_json::{Value, json};

use crate::settings::page::{PageContext, PageEvent, PageLayout, SettingsPage};
use crate::settings::store::{SettingsStore, settings_store};

/// The range the contract allows.
const MINUTES: std::ops::RangeInclusive<u64> = 1..=1440;

struct Wait {
    key: &'static str,
    label: &'static str,
    hint: &'static str,
}

const WAITS: [Wait; 3] = [
    Wait {
        key: "commandMinutes",
        label: "Command (minutes)",
        hint: "After a background command has run this long.",
    },
    Wait {
        key: "subagentSilentMinutes",
        label: "Silent sub-agent (minutes)",
        hint: "After a sub-agent has finished no response or tool call for this long.",
    },
    Wait {
        key: "subagentRunMinutes",
        label: "Busy sub-agent (minutes)",
        hint: "After a sub-agent has worked this long on one prompt, even if it is still active.",
    },
];

fn parse(typed: &str) -> Option<u64> {
    typed.trim().parse().ok().filter(|n| MINUTES.contains(n))
}

pub struct CheckInsPage {
    store: Entity<SettingsStore>,
    inputs: [Entity<TextArea>; WAITS.len()],
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PageEvent> for CheckInsPage {}

impl CheckInsPage {
    pub fn new(ctx: PageContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hub = ctx.documents.read(cx).hub().clone();
        Self::with_store(settings_store(&hub, cx), window, cx)
    }

    fn with_store(
        store: Entity<SettingsStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut subscriptions = vec![cx.observe_in(&store, window, |this, _, window, cx| {
            this.sync(window, cx);
            cx.notify();
        })];
        let inputs = std::array::from_fn(|index| {
            let input = cx.new(|cx| {
                TextArea::new(cx)
                    .single_line(true)
                    .accessible_name(WAITS[index].label)
            });
            subscriptions.push(cx.subscribe_in(
                &input,
                window,
                move |this, _, event: &TextAreaEvent, _, cx| {
                    if matches!(event, TextAreaEvent::Submit) {
                        this.commit(index, cx);
                    }
                },
            ));
            let focus = input.focus_handle(cx);
            // Deferred, because a change made while focus listeners run draws no new frame.
            subscriptions.push(cx.on_blur(&focus, window, move |_, window, cx| {
                cx.defer_in(window, move |this, _, cx| this.commit(index, cx));
            }));
            input
        });
        let mut this = Self {
            store,
            inputs,
            _subscriptions: subscriptions,
        };
        this.sync(window, cx);
        this
    }

    fn saved<'a>(&self, cx: &'a App) -> Option<&'a Value> {
        let saved = self.store.read(cx).draft()?.get("checkIns")?;
        saved.is_object().then_some(saved)
    }

    fn enabled(&self, cx: &App) -> bool {
        self.saved(cx).is_some_and(|saved| saved["enabled"] == true)
    }

    /// Shows the saved values in the fields that are not being edited.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let disabled = !self.enabled(cx);
        for (index, input) in self.inputs.iter().enumerate() {
            let focused = input.focus_handle(cx).is_focused(window);
            input.update(cx, |input, cx| input.set_disabled(disabled, cx));
            if !focused {
                self.show_saved(index, cx);
            }
        }
    }

    fn show_saved(&self, index: usize, cx: &mut Context<Self>) {
        let Some(saved) = self.saved(cx) else { return };
        let text = saved[WAITS[index].key].to_string();
        self.inputs[index].update(cx, |input, cx| {
            if input.text() != text {
                input.load_document(text, cx);
            }
        });
    }

    /// Saves a field that was left or entered; what is not allowed gives way to the saved
    /// value.
    fn commit(&mut self, index: usize, cx: &mut Context<Self>) {
        match parse(self.inputs[index].read(cx).text()) {
            Some(minutes) => self.save(WAITS[index].key, minutes.into(), cx),
            None => self.show_saved(index, cx),
        }
    }

    /// Sends the whole group, because a patch replaces it.
    fn save(&mut self, key: &str, value: Value, cx: &mut Context<Self>) {
        let Some(mut next) = self.saved(cx).cloned() else {
            return;
        };
        if next[key] == value {
            return;
        }
        next[key] = value;
        let patch = json!({ "checkIns": next });
        self.store
            .update(cx, |store, cx| store.update(patch, true, cx));
    }
}

impl SettingsPage for CheckInsPage {
    fn blocks(
        &mut self,
        _item: Option<&str>,
        layout: PageLayout,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        if self.saved(cx).is_none() {
            return vec![("", EmptyState::new("Loading…", "").into_any_element())];
        }
        let page = cx.weak_entity();
        let label = "Check on long-running work";
        let toggle = ToggleRow::new(
            RowText::new(label).description(
                "An agent that waits for a command or sub-agent is asked to check that it isn't stuck. The agent decides what to do. Each check-in is a model turn.",
            ),
            Switch::new("check-ins-enabled", label, self.enabled(cx)).on_toggle(
                move |next, _, cx| {
                    let _ = page.update(cx, |this, cx| this.save("enabled", next.into(), cx));
                },
            ),
        );
        let general = SettingsSection::new("check-ins", "Check-ins").row(toggle);
        let rows = WAITS.iter().zip(&self.inputs).map(|(wait, input)| {
            FieldRow::new(RowText::new(wait.label).description(wait.hint))
                .control(div().w(rems(6.)).child(TextInput::new(input)))
                .stacked(layout.narrow)
                .into_any_element()
        });
        let first = SettingsSection::new("check-ins-first", "First check-in")
            .description("Each further check-in on the same work waits twice as long.")
            .info("Servers started with a readiness check, launches and commands you start yourself are left alone.")
            .divided()
            .rows(rows.collect::<Vec<_>>());
        vec![
            ("check-ins", general.into_any_element()),
            ("first-check-in", first.into_any_element()),
        ]
    }

    fn ready(&self, cx: &App) -> bool {
        self.saved(cx).is_some()
    }
}

#[cfg(test)]
#[path = "tests/check_ins.rs"]
mod tests;
