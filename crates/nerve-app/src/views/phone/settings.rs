//! The phone's settings: what belongs to this phone. Models, profiles and
//! tools are set up on a computer.

use gpui::{
    Context, IntoElement, ParentElement, Render, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, WeakEntity, Window, div, prelude::FluentBuilder, px,
};
use nerve_ui::ThemeId;
use nerve_ui::components::{ChoiceCard, ChoiceCards};
use nerve_ui::prelude::*;

use super::{chevron, list, nav_card, section};
use crate::settings::{theme_card, theme_choice};
use crate::shell::workspace::Workspace;

const TEXT_SIZES: [(&str, &str, f32); 3] = [
    ("small", "Small", 16.),
    ("medium", "Medium", 17.),
    ("large", "Large", 19.),
];

pub struct PhoneSettings {
    pub(super) workspace: WeakEntity<Workspace>,
    scroll: ScrollHandle,
    /// The daemon's remote access status; the inner `None` until it is read.
    pub(super) access: Option<Option<serde_json::Value>>,
    #[cfg(any(target_family = "wasm", target_os = "android"))]
    pub(super) device: super::device::DeviceRow,
    #[cfg(target_family = "wasm")]
    pub(super) push: super::push::PushRow,
}

impl PhoneSettings {
    pub fn new(
        workspace: WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // The user may come back from changing a permission.
        cx.observe_window_activation(window, |_, _, cx| cx.notify())
            .detach();
        Self {
            workspace,
            scroll: ScrollHandle::new(),
            access: None,
            #[cfg(any(target_family = "wasm", target_os = "android"))]
            device: Default::default(),
            #[cfg(target_family = "wasm")]
            push: Default::default(),
        }
    }
}

impl Render for PhoneSettings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let mut rows = Vec::new();
        let servers = crate::servers::known(cx);
        if !servers.is_empty() {
            rows.push(section("Servers", None));
            for server in servers {
                let name = SharedString::from(server.name());
                let state = match server.current {
                    true => "Connected",
                    false => "Tap to switch",
                };
                rows.push(
                    nav_card(
                        format!("server-{name}"),
                        Icon::new(IconName::Server)
                            .color(TextColor::Muted)
                            .into_any_element(),
                        name,
                        Some(state.into()),
                        cx,
                    )
                    .when(server.current, |el| {
                        el.border_color(cx.theme().colors.border.focused)
                            .child(Icon::new(IconName::Check).color(TextColor::Accent))
                    })
                    .on_click(move |_, _, cx| {
                        if !server.current {
                            crate::servers::switch(&server.origin, cx);
                        }
                    })
                    .into_any_element(),
                );
            }
            if crate::servers::can_add() {
                rows.push(
                    nav_card(
                        "phone-add-server",
                        Icon::new(IconName::Plus)
                            .color(TextColor::Muted)
                            .into_any_element(),
                        "Add server".into(),
                        None,
                        cx,
                    )
                    .child(chevron())
                    .on_click(|_, _, cx| crate::servers::add(cx))
                    .into_any_element(),
                );
            }
        }
        #[cfg(any(target_family = "wasm", target_os = "android"))]
        {
            self.load_device(cx);
            rows.extend(self.device_rows(cx));
        }
        #[cfg(target_family = "wasm")]
        {
            self.load_push(cx);
            rows.extend(self.push_rows(cx));
        }
        #[cfg(target_os = "android")]
        rows.extend(self.notification_rows(cx));
        self.load_access(cx);
        rows.extend(self.access_rows(cx));
        rows.push(section("Theme", None));
        rows.push(
            theme_choice(cx)
                .columns(2)
                .cards(ThemeId::ALL.map(theme_card))
                .into_any_element(),
        );
        rows.push(section("Text size", None));
        let size = f32::from(window.rem_size());
        let selected = TEXT_SIZES
            .iter()
            .find(|(_, _, rem)| *rem == size)
            .map(|(id, ..)| *id);
        let workspace = self.workspace.clone();
        rows.push(
            ChoiceCards::new("phone-text-size", "Text size")
                .columns(TEXT_SIZES.len())
                .cards(TEXT_SIZES.map(|(id, label, rem)| {
                    // In pixels: a sample must not grow with the choice.
                    let sample = h_flex()
                        .h(px(48.))
                        .justify_center()
                        .text_size(px(rem * 1.4))
                        .child("Aa");
                    ChoiceCard::new(id, label).preview(sample)
                }))
                .selected(selected)
                .on_select(move |picked, window, cx| {
                    let size = TEXT_SIZES.iter().find(|(id, ..)| *id == picked.as_ref());
                    if let Some((.., rem)) = size {
                        let _ =
                            workspace.update(cx, |w, cx| w.set_phone_text_size(*rem, window, cx));
                    }
                })
                .into_any_element(),
        );
        rows.push(section("Everything else", None));
        rows.push(
            div()
                .child(
                    Label::new(
                        "Providers, agents, tools and project settings are available in Nerve on \
                         a computer.",
                    )
                    .role(TextRole::Caption)
                    .color(TextColor::Muted),
                )
                .into_any_element(),
        );
        list("phone-settings-list", &self.scroll, rows, px(24.))
    }
}
