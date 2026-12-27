//! Settings › About (the web's `AboutSettingsPage`) and its Shortcuts
//! sub-page.

use crate::capabilities::capabilities;
use gpui::{
    AnyElement, AppContext as _, Context, Entity, EventEmitter, IntoElement, ParentElement,
    SharedString, Styled, Subscription, Window, div,
};
use nerve_ui::components::{
    Button, ButtonStyle, CopyButton, FieldRow, PageItem, PageList, RowText, SettingsSection,
};
use nerve_ui::prelude::*;
use serde_json::{Value, json};

use super::shortcuts;
use crate::settings::api::Method;
use crate::settings::page::{PageContext, PageEvent, PageLayout, SettingsPage};

const REPOSITORY: &str = "https://github.com/ThilinaTLM/nerve";

/// (title, summary, address, icon)
const LINKS: [(&str, &str, &str, IconName); 5] = [
    (
        "Website",
        "nerve.tlmtech.dev",
        "https://nerve.tlmtech.dev",
        IconName::Globe,
    ),
    (
        "Documentation",
        "Guides and reference",
        "https://nerve.tlmtech.dev/start/",
        IconName::BookOpen,
    ),
    (
        "Source code",
        "github.com/ThilinaTLM/nerve",
        REPOSITORY,
        IconName::Code2,
    ),
    (
        "Releases",
        "What changed in each version",
        "https://github.com/ThilinaTLM/nerve/releases",
        IconName::Tag,
    ),
    (
        "Issues",
        "Report a problem or ask for a feature",
        "https://github.com/ThilinaTLM/nerve/issues",
        IconName::CircleDot,
    ),
];

fn display_version(version: &str) -> String {
    format!("v{}", version.strip_prefix('v').unwrap_or(version))
}

/// Major, minor, patch and the pre-release identifiers.
fn parse_version(version: &str) -> Option<([u64; 3], Vec<&str>)> {
    let version = version.trim();
    let version = version.strip_prefix('v').unwrap_or(version);
    let version = version.split('+').next()?;
    let (core, pre) = match version.split_once('-') {
        Some((core, pre)) => (core, pre.split('.').collect()),
        None => (version, Vec::new()),
    };
    let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
    let core = [parts.next()??, parts.next()??, parts.next()??];
    (parts.next().is_none() && pre.iter().all(|p| !p.is_empty())).then_some((core, pre))
}

/// `latest` is strictly newer than `current`, by semantic version precedence.
fn outdated(current: &str, latest: &str) -> bool {
    use std::cmp::Ordering;
    let (Some((current, a)), Some((latest, b))) = (parse_version(current), parse_version(latest))
    else {
        return false;
    };
    let order = current
        .cmp(&latest)
        .then_with(|| match (a.is_empty(), b.is_empty()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => {
                let key = |p: &str| match p.parse::<u64>() {
                    Ok(n) => (0, n, String::new()),
                    Err(_) => (1, 0, p.to_string()),
                };
                a.iter().map(|p| key(p)).cmp(b.iter().map(|p| key(p)))
            }
        });
    order == Ordering::Less
}

pub struct AboutPage {
    version: Option<String>,
    /// `{ version, releaseUrl }`; `None` while unknown or unreachable.
    latest: Option<Value>,
    shortcuts: Entity<shortcuts::Shortcuts>,
    _subscription: Subscription,
}

impl EventEmitter<PageEvent> for AboutPage {}

impl AboutPage {
    pub fn new(ctx: PageContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let api = ctx.documents.read(cx).api();
        let shortcuts = cx.new(|cx| shortcuts::Shortcuts::new(window, cx));
        let subscription = cx.observe(&shortcuts, |_, _, cx| cx.notify());
        let status = api.call(Method::Status, json!({}));
        let release = api.call(Method::LatestRelease, json!({}));
        cx.spawn(async move |this, cx| {
            let status = status.await;
            let _ = this.update(cx, |this, cx| {
                this.version = status
                    .ok()
                    .and_then(|s| s["version"].as_str().map(Into::into));
                cx.notify();
            });
            let release = release.await;
            let _ = this.update(cx, |this, cx| {
                this.latest = release.ok().filter(|r| r["version"].is_string());
                cx.notify();
            });
        })
        .detach();
        Self {
            version: None,
            latest: None,
            shortcuts,
            _subscription: subscription,
        }
    }
}

fn link_button(id: &'static str, label: &'static str, url: String) -> Button {
    Button::new(id, label)
        .style(ButtonStyle::Outlined)
        .size(ControlSize::Small)
        .on_click(move |_, _, cx| crate::markdown::links::open_web(&url, cx))
}

fn command(id: &'static str, label: &'static str, command: String, cx: &gpui::App) -> AnyElement {
    div()
        .h_flex()
        .gap_2()
        .px_2()
        .py_1()
        .rounded_sm()
        .bg(cx.theme().colors.surface.well)
        .child(div().flex_1().min_w_0().font_mono().child(command.clone()))
        .child(CopyButton::new(id, command).label(label))
        .into_any_element()
}

impl SettingsPage for AboutPage {
    fn blocks(
        &mut self,
        item: Option<&str>,
        _layout: PageLayout,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, AnyElement)> {
        if item == Some("shortcuts") {
            return self
                .shortcuts
                .update(cx, |shortcuts, cx| shortcuts.blocks(cx));
        }
        let version = self.version.as_deref();
        let latest = self.latest.as_ref().and_then(|l| l["version"].as_str());
        let newer = version.zip(latest).is_some_and(|(v, l)| outdated(v, l));
        let status = match (version, latest) {
            (None, _) => "Reading the version.".to_string(),
            (_, None) => {
                "Couldn't check for a newer release. Nerve tries again on its own.".to_string()
            }
            (_, Some(latest)) if newer => format!("{} is available.", display_version(latest)),
            _ => "Up to date.".to_string(),
        };
        let title = version.map_or_else(
            || "Nerve".to_string(),
            |v| format!("Nerve {}", display_version(v)),
        );
        let mut row = FieldRow::new(RowText::new(title).description(status));
        if let Some(url) = self.latest.as_ref().and_then(|l| l["releaseUrl"].as_str()) {
            row = row.control(div().h_flex().justify_end().w_full().child(link_button(
                "about-release-notes",
                "Release notes",
                url.to_string(),
            )));
        }
        let mut section = SettingsSection::new("about-version", "Version")
            .divided()
            .row(row);
        if newer && let Some(latest) = latest {
            // What this client was started with: the desktop app, or the
            // package that serves the browser client.
            let package = if capabilities().local_files {
                "@nervekit/desktop"
            } else {
                "@nervekit/web"
            };
            let commands = div()
                .v_flex()
                .w_full()
                .gap_1()
                .child(command(
                    "about-copy-latest",
                    "Copy latest release command",
                    format!("npx {package}@latest"),
                    cx,
                ))
                .child(
                    div()
                        .text_color(cx.theme().colors.text.muted)
                        .child("Or pin this release"),
                )
                .child(command(
                    "about-copy-pinned",
                    "Copy pinned release command",
                    format!("npx {package}@{latest}"),
                    cx,
                ));
            section = section.row(
                FieldRow::new(
                    RowText::new("Run the latest release")
                        .description("Quit Nerve, then start it with one of these."),
                )
                .stacked(true)
                .control(commands),
            );
        }
        let license = SettingsSection::new("about-license", "License")
            .divided()
            .row(
                FieldRow::new(
                    RowText::new("Apache License 2.0").description("Nerve is open source."),
                )
                .control(div().h_flex().justify_end().w_full().child(link_button(
                    "about-view-license",
                    "View license",
                    format!("{REPOSITORY}/blob/main/LICENSE"),
                ))),
            );
        let links =
            PageList::new("about-links", "Links").rows(LINKS.map(|(title, summary, url, icon)| {
                PageItem::new(SharedString::from(format!("link-{title}")), title)
                    .icon(icon)
                    .summary(summary)
                    .on_open(
                        format!("Open {} in the browser", title.to_lowercase()),
                        move |_, cx| crate::markdown::links::open_web(url, cx),
                    )
            }));
        vec![
            ("version", section.into_any_element()),
            ("license", license.into_any_element()),
            (
                "links",
                SettingsSection::new("about-link-section", "Links")
                    .bare()
                    .row(links)
                    .into_any_element(),
            ),
        ]
    }
}

#[cfg(test)]
#[path = "tests/about.rs"]
mod tests;
