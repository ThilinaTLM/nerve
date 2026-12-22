//! Settings › Advanced (the web's `SystemSettingsPage`): the application
//! configuration, saved one field at a time, and what the daemon reports
//! about itself. This client starts its daemon from the environment, so the
//! Electron startup options are labelled as the desktop app's.

use std::collections::HashMap;

use chrono::{DateTime, Local};
use gpui::{
    AnyElement, AppContext as _, Context, Entity, EventEmitter, Focusable as _, IntoElement,
    ParentElement, SharedString, Styled, Subscription, Window, div, rems,
};
use nerve_ui::components::{
    Callout, EmptyState, FieldRow, RowText, Select, SettingsSection, Switch, TextInput, ToggleRow,
};
use nerve_ui::prelude::*;
use nerve_ui::theme::Tone;
use nerve_ui::{TextArea, TextAreaEvent};
use serde_json::{Value, json};

use crate::settings::api::Method;
use crate::settings::app_config::{AppConfig, Field, Key, Leaf, NotSaved};
use crate::settings::page::{PageContext, PageEvent, PageLayout, SettingsPage};

/// A setting typed into a field.
#[derive(Clone, Copy)]
struct Input {
    key: Key,
    label: &'static str,
    hint: &'static str,
    /// The unit after the label.
    unit: &'static str,
    /// The allowed whole numbers; `None` for text.
    range: Option<(u64, u64)>,
    /// Saved through `logging` instead of `application.<group>`.
    logging: bool,
}

const fn input(key: Key, label: &'static str, hint: &'static str) -> Input {
    Input {
        key,
        label,
        hint,
        unit: "",
        range: None,
        logging: false,
    }
}

const fn number(input: Input, unit: &'static str, min: u64, max: u64) -> Input {
    Input {
        unit,
        range: Some((min, max)),
        ..input
    }
}

const fn logging(input: Input) -> Input {
    Input {
        logging: true,
        ..input
    }
}

const ANY: u64 = u32::MAX as u64;

const HOST: Input = input(
    ("network", "host"),
    "Bind host",
    "Use 127.0.0.1 for local-only or 0.0.0.0 for all interfaces.",
);
const PORT: Input = number(
    input(
        ("network", "port"),
        "HTTP port",
        "Port used by the desktop and browser workbench.",
    ),
    "",
    1,
    65_535,
);
const RETENTION: Input = logging(number(
    input(
        ("diagnostics", "retentionDays"),
        "Diagnostic retention",
        "How long application logs and crash or Node diagnostic reports are retained.",
    ),
    "days",
    1,
    ANY,
));
const BUFFER: Input = logging(number(
    input(
        ("diagnostics", "maxBufferedLogs"),
        "Buffered records",
        "Maximum recent records kept available for the Logs view.",
    ),
    "",
    1,
    ANY,
));
const MODEL_RUNS: Input = input(
    ("resources", "maxConcurrentModelRuns"),
    "Concurrent model runs",
    "Maximum primary conversation runs allowed to progress at once.",
);
const TOOLS: Input = input(
    ("resources", "maxParallelToolsPerRun"),
    "Parallel tools per conversation",
    "Maximum tools from one model-generated batch that may execute together.",
);
const PROCESSES: Input = input(
    ("resources", "maxActiveProcesses"),
    "Managed processes",
    "Global ceiling for active shell, Python, and task subprocesses.",
);
const TIMEOUT: Input = number(
    input(
        ("daemon", "startupTimeoutMs"),
        "Startup timeout",
        "How long Electron waits for an owned daemon.",
    ),
    "ms",
    1,
    ANY,
);
const HEAP: Input = number(
    input(
        ("daemon", "maxOldSpaceMb"),
        "Maximum heap",
        "Node.js old-space limit for a daemon the desktop app starts. Lower legacy or environment values are raised to the 512 MB supported minimum.",
    ),
    "MB",
    512,
    ANY,
);

const INPUTS: [Input; 6] = [HOST, PORT, RETENTION, BUFFER, TIMEOUT, HEAP];

const LOG_LEVELS: [(&str, &str); 4] = [
    ("debug", "Debug"),
    ("info", "Info"),
    ("warn", "Warning"),
    ("error", "Error"),
];
const OZONE: [(&str, &str); 3] = [("auto", "Auto"), ("x11", "X11"), ("wayland", "Wayland")];
const HINTING: [(&str, &str); 5] = [
    ("system", "System"),
    ("none", "None"),
    ("slight", "Slight"),
    ("medium", "Medium"),
    ("full", "Full"),
];

fn patch((group, key): Key, logging: bool, value: Value) -> Value {
    if logging {
        json!({ "logging": { key: value } })
    } else {
        json!({ "application": { group: { key: value } } })
    }
}

/// What typing `typed` into a field would save; `None` when it is not allowed.
fn parse(input: Input, typed: &str) -> Option<Value> {
    let typed = typed.trim();
    let Some((min, max)) = input.range else {
        return (!typed.is_empty()).then(|| typed.into());
    };
    typed
        .parse::<u64>()
        .ok()
        .filter(|n| (min..=max).contains(n))
        .map(Into::into)
}

/// The hint with where a fixed value comes from, or what is still active.
fn describe(base: &str, leaf: &Leaf, raw: &Value) -> String {
    let shown = |v: &Value| match v {
        Value::Bool(on) => if *on { "On" } else { "Off" }.to_string(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    if let Some(locked) = &leaf.locked {
        let locked = locked.trim_end_matches('.');
        return if raw["activeValue"] == raw["savedValue"] {
            format!("{base} {locked}.")
        } else {
            format!("{base} {locked}; saved {}.", shown(&raw["savedValue"]))
        };
    }
    if raw["pendingRestart"] == true {
        return format!(
            "{base} Applies after restart; active {}.",
            shown(&raw["activeValue"])
        );
    }
    base.to_string()
}

pub struct AdvancedPage {
    config: Entity<AppConfig>,
    status: Option<Value>,
    inputs: HashMap<Key, Field>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PageEvent> for AdvancedPage {}

impl AdvancedPage {
    pub fn new(ctx: PageContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let api = ctx.documents.read(cx).api();
        let config = AppConfig::new(&ctx.documents, cx);
        let mut subscriptions = vec![
            cx.observe_in(&config, window, |this, _, window, cx| {
                this.sync(window, cx);
                cx.notify();
            }),
            // A value that was not written must not stay on screen.
            cx.subscribe(&config, |this: &mut Self, config, event: &NotSaved, cx| {
                for key in &event.0 {
                    if let Some(field) = this.inputs.get_mut(key) {
                        field.revert(&config, cx);
                    }
                }
            }),
        ];
        let inputs = INPUTS
            .into_iter()
            .map(|field| {
                let area = cx.new(|cx| {
                    TextArea::new(cx)
                        .single_line(true)
                        .accessible_name(field.label)
                });
                subscriptions.push(cx.subscribe_in(
                    &area,
                    window,
                    move |this, _, event: &TextAreaEvent, _, cx| {
                        if matches!(event, TextAreaEvent::Submit) {
                            this.commit(field, cx);
                        }
                    },
                ));
                let focus = area.focus_handle(cx);
                subscriptions
                    .push(cx.on_blur(&focus, window, move |this, _, cx| this.commit(field, cx)));
                (field.key, Field::new(field.key, area))
            })
            .collect();
        let reply = api.call(Method::Status, json!({}));
        cx.spawn(async move |this, cx| {
            let result = reply.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(status) => {
                    this.status = Some(status);
                    cx.notify();
                }
                Err(error) => log::warn!("status: {error}"),
            });
        })
        .detach();
        let mut this = Self {
            config,
            status: None,
            inputs,
            _subscriptions: subscriptions,
        };
        this.sync(window, cx);
        this
    }

    /// Shows the saved values in the fields that are not being edited.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for field in self.inputs.values_mut() {
            field.sync(&self.config, window, cx);
        }
    }

    /// Saves a field that was left or entered.
    fn commit(&mut self, input: Input, cx: &mut Context<Self>) {
        let Some(field) = self.inputs.get_mut(&input.key) else {
            return;
        };
        field.commit(
            &self.config,
            |typed| parse(input, typed),
            |value| patch(input.key, input.logging, value.clone()),
            cx,
        );
        cx.notify();
    }

    fn save(&mut self, key: Key, logging: bool, value: Value, cx: &mut Context<Self>) {
        self.config.update(cx, |config, cx| {
            let seen = vec![config.seen(key)];
            config.save(patch(key, logging, value), seen, cx);
        });
    }

    fn leaf(&self, key: Key, cx: &gpui::App) -> Option<(Leaf, Value)> {
        let config = self.config.read(cx);
        let raw = config.snapshot.as_ref()?["application"][key.0][key.1].clone();
        Some((config.leaf(key)?, raw))
    }

    fn input_row(&self, field: Input, cx: &gpui::App) -> Option<AnyElement> {
        let (leaf, raw) = self.leaf(field.key, cx)?;
        let title = if field.unit.is_empty() {
            field.label.to_string()
        } else {
            format!("{} ({})", field.label, field.unit)
        };
        let text = RowText::new(title).description(describe(field.hint, &leaf, &raw));
        // A value that cannot be changed is shown as text.
        let control = if !leaf.editable {
            div()
                .w_full()
                .text_color(cx.theme().colors.text.muted)
                .child(leaf.text())
                .into_any_element()
        } else {
            div()
                .w_full()
                .child(TextInput::new(&self.inputs[&field.key].input))
                .into_any_element()
        };
        Some(FieldRow::new(text).control(control).into_any_element())
    }

    fn toggle_row(
        &self,
        id: &'static str,
        key: Key,
        label: &'static str,
        hint: &'static str,
        // The values that mean on and off.
        values: (Value, Value),
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (leaf, raw) = self.leaf(key, cx)?;
        let page = cx.weak_entity();
        let on = leaf.value == values.0;
        let switch = Switch::new(id, label, on)
            .disabled(!leaf.editable)
            .on_toggle(move |next, _, cx| {
                let value = if next { &values.0 } else { &values.1 }.clone();
                let _ = page.update(cx, |this, cx| this.save(key, false, value, cx));
            });
        Some(
            ToggleRow::new(
                RowText::new(label).description(describe(hint, &leaf, &raw)),
                switch,
            )
            .into_any_element(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn select_row(
        &self,
        id: &'static str,
        key: Key,
        logging: bool,
        label: &'static str,
        hint: &'static str,
        options: &[(&'static str, &'static str)],
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (leaf, raw) = self.leaf(key, cx)?;
        let page = cx.weak_entity();
        let select = Select::new(
            id,
            label,
            options
                .iter()
                .map(|(v, l)| (SharedString::from(*v), SharedString::from(*l)))
                .collect(),
            leaf.text(),
        )
        .full_width()
        .disabled(!leaf.editable)
        .on_change(move |next, _, cx| {
            let value = Value::from(next.to_string());
            let _ = page.update(cx, |this, cx| this.save(key, logging, value, cx));
        });
        Some(
            FieldRow::new(RowText::new(label).description(describe(hint, &leaf, &raw)))
                .control(div().w(rems(14.)).child(select))
                .into_any_element(),
        )
    }
}

/// A read-only fact.
fn fact(label: &'static str, value: impl Into<String>) -> AnyElement {
    div()
        .h_flex()
        .flex_wrap()
        .justify_between()
        .gap_x_4()
        .px_3()
        .py_2()
        .child(label)
        .child(div().min_w_0().child(value.into()))
        .into_any_element()
}

impl SettingsPage for AdvancedPage {
    fn blocks(
        &mut self,
        _item: Option<&str>,
        _layout: PageLayout,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        let mut blocks = self.config.read(cx).notices(&[], cx);
        let Some(snapshot) = self.config.read(cx).snapshot.clone() else {
            blocks.push(("", EmptyState::new("Loading…", "").into_any_element()));
            return blocks;
        };
        let section =
            |id: &'static str, title: &'static str| SettingsSection::new(id, title).divided();
        let listener = section("advanced-network", "Listener")
            .description("Where the daemon listens on this computer. Phone and remote access are on the Remote access page.")
            .rows([HOST, PORT].into_iter().filter_map(|f| self.input_row(f, cx)).collect::<Vec<_>>());
        blocks.push(("network", listener.into_any_element()));

        let on_off = || (Value::Bool(true), Value::Bool(false));
        let mut rows: Vec<AnyElement> = Vec::new();
        rows.extend(self.toggle_row(
            "advanced-logging",
            ("diagnostics", "loggingEnabled"),
            "Application logging",
            "Write desktop and daemon application logs under the data directory.",
            on_off(),
            cx,
        ));
        rows.extend(self.toggle_row(
            "advanced-performance",
            ("diagnostics", "performanceEnabled"),
            "Performance sampling",
            "Write lightweight local process and subsystem samples for profiling.",
            on_off(),
            cx,
        ));
        rows.extend(self.select_row(
            "advanced-log-level",
            ("diagnostics", "level"),
            true,
            "Log level",
            "Minimum severity written by the daemon logger.",
            &LOG_LEVELS,
            cx,
        ));
        rows.extend(
            [RETENTION, BUFFER]
                .into_iter()
                .filter_map(|f| self.input_row(f, cx)),
        );
        blocks.push((
            "diagnostics",
            section("advanced-diagnostics", "Diagnostics")
                .rows(rows)
                .into_any_element(),
        ));

        let mut rows: Vec<AnyElement> = Vec::new();
        // The daemon has nowhere to store these values yet, so none can be
        // changed.
        rows.push(
            div()
                .p_3()
                .child(Callout::new(
                    "advanced-resources-fixed",
                    Tone::Info,
                    "Resource limits can't be changed at the moment. Nerve sets them automatically.",
                ))
                .into_any_element(),
        );
        if let Some((leaf, raw)) = self.leaf(("resources", "mode"), cx) {
            let label = "Automatic resource limits";
            let hint = "Choose safe concurrency from the effective CPU and system memory detected when the daemon starts.";
            rows.push(
                ToggleRow::new(
                    RowText::new(label).description(describe(hint, &leaf, &raw)),
                    Switch::new("advanced-automatic", label, leaf.value == "automatic")
                        .disabled(true),
                )
                .into_any_element(),
            );
        }
        let context = &snapshot["context"];
        let detected = &context["resources"]["detected"];
        let effective = &context["resources"]["effective"];
        rows.push(fact(
            "Effective CPU",
            format!("{} workers", detected["effectiveCpuCount"]),
        ));
        rows.push(fact(
            "System memory",
            format!(
                "{:.1} GB",
                detected["totalMemoryMb"].as_f64().unwrap_or(0.) / 1024.
            ),
        ));
        // The limits in effect, not the unused saved ones.
        rows.extend(
            [MODEL_RUNS, TOOLS, PROCESSES]
                .into_iter()
                .filter_map(|field| {
                    let (leaf, raw) = self.leaf(field.key, cx)?;
                    let text =
                        RowText::new(field.label).description(describe(field.hint, &leaf, &raw));
                    let row = FieldRow::new(text).control(
                        div()
                            .w_full()
                            .text_color(cx.theme().colors.text.muted)
                            .child(effective[field.key.1].to_string()),
                    );
                    Some(row.into_any_element())
                }),
        );
        blocks.push((
            "resource-concurrency",
            section("advanced-resources", "Resource concurrency")
                .info("Nerve automatically chooses separate limits for model runs, tool batches, and managed processes.")
                .rows(rows)
                .into_any_element(),
        ));

        let daemon = section("advanced-daemon", "Daemon")
            .description(
                "For the Electron desktop app. This app takes both from its environment instead.",
            )
            .rows(
                [TIMEOUT, HEAP]
                    .into_iter()
                    .filter_map(|f| self.input_row(f, cx))
                    .collect::<Vec<_>>(),
            );
        blocks.push(("daemon", daemon.into_any_element()));

        let rendering = if context["platform"] == "linux" {
            let mut rows: Vec<AnyElement> = Vec::new();
            rows.extend(self.select_row(
                "advanced-ozone",
                ("electron", "ozonePlatform"),
                false,
                "Ozone platform",
                "Choose automatic, X11, or Wayland rendering.",
                &OZONE,
                cx,
            ));
            rows.extend(self.select_row(
                "advanced-hinting",
                ("electron", "fontRenderHinting"),
                false,
                "Font render hinting",
                "Control Chromium font hinting on Linux.",
                &HINTING,
                cx,
            ));
            section("advanced-rendering", "Desktop rendering")
                .description("Linux Electron startup options; they don't change this app. Restart the desktop app after changing them.")
                .rows(rows)
                .into_any_element()
        } else {
            Callout::new(
                "advanced-rendering-elsewhere",
                Tone::Info,
                "Electron rendering controls apply only to the Linux desktop app.",
            )
            .into_any_element()
        };
        blocks.push(("desktop-rendering", rendering));

        let owned = self
            .config
            .read(cx)
            .hub
            .read(cx)
            .connection
            .read(cx)
            .owns_daemon();
        let yes = |key: &str, yes: &'static str, no: &'static str| {
            if context[key] == true { yes } else { no }
        };
        let launch = section("advanced-launch", "Launch context").rows([
            fact(
                "Data directory source",
                context["dataDirSource"].as_str().unwrap_or("—"),
            ),
            fact("Platform", context["platform"].as_str().unwrap_or("—")),
            fact(
                "Daemon ownership",
                if owned {
                    "started by this app"
                } else {
                    "not started by this app"
                },
            ),
            fact(
                "Web assets",
                yes("webAssetsOverridden", "overridden", "bundled/default"),
            ),
            fact(
                "Proxy",
                yes("proxyConfigured", "configured", "not configured"),
            ),
        ]);
        blocks.push(("launch-context", launch.into_any_element()));

        let status = self.status.clone().unwrap_or(Value::Null);
        let text = |value: &Value| value.as_str().unwrap_or("—").to_string();
        let started = status["startedAt"]
            .as_str()
            .and_then(|at| DateTime::parse_from_rfc3339(at).ok())
            .map_or_else(
                || "—".to_string(),
                |at| {
                    at.with_timezone(&Local)
                        .format("%Y-%m-%d %H:%M")
                        .to_string()
                },
            );
        let information = section("advanced-information", "System information").rows([
            fact(
                "Daemon",
                status["daemonId"].as_str().unwrap_or("not loaded"),
            ),
            fact("Version", text(&status["version"])),
            fact("Started", started),
            fact(
                "Index",
                if status["storage"]["indexHealthy"] == true {
                    "healthy"
                } else {
                    "unknown"
                },
            ),
            fact("Data directory", text(&status["dataDir"])),
            fact("SQLite", text(&status["storage"]["sqlitePath"])),
        ]);
        blocks.push(("system-information", information.into_any_element()));
        blocks
    }

    fn ready(&self, cx: &gpui::App) -> bool {
        self.config.read(cx).snapshot.is_some()
    }
}

#[cfg(test)]
#[path = "tests/advanced.rs"]
mod tests;
