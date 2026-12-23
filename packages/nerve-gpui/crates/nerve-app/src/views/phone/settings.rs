//! The phone's settings: what belongs to this phone. Models, profiles and
//! tools are set up on a computer.

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, WeakEntity, Window, div,
};
use nerve_ui::components::{SegmentOption, SegmentedControl};
use nerve_ui::prelude::*;
use nerve_ui::{ThemeId, set_theme};

use super::{nav_row, row, section};
use crate::local_storage::LocalStorage;
use crate::shell::workspace::Workspace;

const TEXT_SIZES: [(&str, &str, f32); 3] = [
    ("small", "Small", 16.),
    ("medium", "Medium", 17.),
    ("large", "Large", 19.),
];

pub struct PhoneSettings {
    workspace: WeakEntity<Workspace>,
}

impl PhoneSettings {
    pub fn new(workspace: WeakEntity<Workspace>) -> Self {
        Self { workspace }
    }
}

impl Render for PhoneSettings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        nerve_ui::perf_rendered!();
        let mut rows = Vec::new();
        let servers = crate::servers::known();
        if !servers.is_empty() {
            rows.push(section("Servers", None));
            for server in servers {
                let name = SharedString::from(server.name().to_string());
                rows.push(
                    row(format!("server-{name}"), name.clone(), cx)
                        .h_flex()
                        .gap_3()
                        .child(Icon::new(IconName::Server).color(TextColor::Muted))
                        .child(div().flex_1().min_w_0().child(Label::new(name).truncate()))
                        .children(
                            server
                                .current
                                .then(|| Icon::new(IconName::Check).color(TextColor::Accent)),
                        )
                        .on_click(move |_, _, cx| {
                            if !server.current {
                                crate::servers::switch(&server.origin, cx);
                            }
                        })
                        .into_any_element(),
                );
            }
            rows.push(
                nav_row(
                    "phone-add-server",
                    Icon::new(IconName::Plus)
                        .color(TextColor::Muted)
                        .into_any_element(),
                    "Add server".into(),
                    None,
                    cx,
                )
                .on_click(|_, _, cx| crate::servers::add(cx))
                .into_any_element(),
            );
        }
        rows.push(section("Theme", None));
        let current = cx.theme().id;
        for theme in ThemeId::ALL {
            let (label, _, icon) = crate::settings::theme_card_text(theme);
            rows.push(
                row(format!("theme-{}", theme.key()), label.into(), cx)
                    .h_flex()
                    .gap_3()
                    .child(Icon::new(icon).color(TextColor::Muted))
                    .child(div().flex_1().child(label))
                    .children(
                        (theme == current)
                            .then(|| Icon::new(IconName::Check).color(TextColor::Accent)),
                    )
                    .on_click(move |_, _, cx| {
                        LocalStorage::set(cx, crate::start::THEME_KEY, theme.key());
                        set_theme(theme, cx);
                    })
                    .into_any_element(),
            );
        }
        rows.push(section("Text size", None));
        let size = f32::from(window.rem_size());
        let selected = TEXT_SIZES
            .iter()
            .find(|(_, _, rem)| *rem == size)
            .map(|(id, ..)| *id);
        let workspace = self.workspace.clone();
        rows.push(
            div()
                .px_4()
                .py_1()
                .child(
                    SegmentedControl::new("phone-text-size", "Text size")
                        .size(ControlSize::Medium)
                        .options(TEXT_SIZES.map(|(id, label, _)| SegmentOption::new(id, label)))
                        .selected(selected)
                        .on_select(move |picked, window, cx| {
                            let size = TEXT_SIZES.iter().find(|(id, ..)| *id == picked.as_ref());
                            if let Some((.., rem)) = size {
                                let _ = workspace
                                    .update(cx, |w, cx| w.set_phone_text_size(*rem, window, cx));
                            }
                        }),
                )
                .into_any_element(),
        );
        rows.push(section("Everything else", None));
        rows.push(
            div()
                .px_4()
                .child(
                    Label::new("Models, profiles and tools are set up on a computer.")
                        .role(TextRole::Caption)
                        .color(TextColor::Muted),
                )
                .into_any_element(),
        );
        div()
            .id("phone-settings-list")
            .size_full()
            .overflow_y_scroll()
            .pb_6()
            .children(rows)
    }
}
