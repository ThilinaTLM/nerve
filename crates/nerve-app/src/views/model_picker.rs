//! The parts of the model picker the composer and Settings share: the grouped
//! model list and the reasoning-level footer under it.

use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, Window};
use nerve_client::contracts::ModelInfo;
use nerve_ui::prelude::*;

use crate::composer::settings::{ModelRef, ThinkingLevel, provider_display_name};

/// A model's display name: the provider is the section title, so `label`
/// (which repeats it) is the fallback.
pub fn model_name(m: &ModelInfo) -> String {
    if m.name.is_empty() {
        m.label.clone()
    } else {
        m.name.clone()
    }
}

/// A model's name for a narrow toolbar, without the parts that say least: the
/// provider before a slash or colon, a note in brackets and a release date.
/// `Anthropic: Claude Opus 4.5 (latest)` becomes `Claude Opus 4.5`.
pub fn short_model_name(name: &str) -> String {
    let short = name.split(" (").next().unwrap_or(name);
    let short = short.rsplit(['/', ':']).next().unwrap_or(short).trim();
    let is_date = |word: &str| {
        let digits = word.chars().filter(char::is_ascii_digit).count();
        digits >= 4 && word.chars().all(|c| c.is_ascii_digit() || c == '-')
    };
    let mut words: Vec<&str> = short.split(' ').collect();
    while words.len() > 1 && words.last().is_some_and(|word| is_date(word)) {
        words.pop();
    }
    let mut short = words.join(" ");
    // In an id the date follows a hyphen: `claude-opus-4-5-20251101`.
    if let Some((rest, last)) = short.rsplit_once('-')
        && last.len() >= 6
        && is_date(last)
    {
        short = rest.to_string();
    }
    if short.is_empty() {
        name.to_string()
    } else {
        short
    }
}

/// The models grouped by provider; rows are identified as `provider/model`.
pub fn model_sections(
    models: &[&ModelInfo],
    current: Option<&ModelRef>,
    locked: Option<&str>,
) -> Vec<PickerSection> {
    let mut providers: Vec<(&str, Vec<PickerItem>)> = Vec::new();
    for m in models {
        let checked = current.is_some_and(|c| c.provider == m.provider && c.model_id == m.model_id);
        let images = m.input.iter().any(|i| i.to_string() == "image");
        let item = PickerItem::new(format!("{}/{}", m.provider, m.model_id), model_name(m))
            .icon(provider_icon(&m.provider, &m.model_id))
            .keyword(m.model_id.clone())
            .trailing(compact_tokens(m.context_window))
            .badges(vec![
                images.then_some((IconName::Image, TextColor::Status(Tone::Info))),
                m.reasoning.then_some((IconName::Brain, TextColor::Accent)),
            ])
            .checked(checked)
            .disabled(locked.map(|p| format!("Locked by {p}")));
        match providers.iter_mut().find(|(p, _)| *p == m.provider) {
            Some((_, list)) => list.push(item),
            None => providers.push((&m.provider, vec![item])),
        }
    }
    let mut providers: Vec<_> = providers
        .into_iter()
        .map(|(provider, items)| (provider_display_name(provider), items))
        .collect();
    providers.sort_by(|a, b| a.0.cmp(&b.0));
    providers
        .into_iter()
        .map(|(provider, items)| PickerSection::new(Some(provider), items))
        .collect()
}

/// The model a picker row stands for.
pub fn model_of(id: &str) -> Option<ModelRef> {
    let (provider, model_id) = id.split_once('/')?;
    Some(ModelRef {
        provider: provider.to_string(),
        model_id: model_id.to_string(),
    })
}

/// The reasoning-level control under the model list. Nothing for a model
/// with at most one level.
pub fn reasoning_footer(
    levels: &[ThinkingLevel],
    current: ThinkingLevel,
    model_label: &str,
    locked: Option<&str>,
    on_select: impl Fn(ThinkingLevel, &mut Window, &mut App) + 'static,
) -> AnyElement {
    if levels.len() <= 1 {
        return gpui::div().into_any_element();
    }
    v_flex()
        .gap_1()
        .px_0p5()
        .pb_0p5()
        .child(
            h_flex()
                .gap_1()
                .px_1p5()
                .when(locked.is_some(), |el| {
                    el.child(Icon::new(IconName::Lock).size(IconSize::XSmall))
                })
                .child(
                    Label::new(match locked {
                        Some(profile) => {
                            format!("Reasoning · {model_label} · locked by {profile}")
                        }
                        None => format!("Reasoning · {model_label}"),
                    })
                    .color(TextColor::Muted)
                    .truncate(),
                ),
        )
        .child(
            SegmentedControl::new("reasoning-level", "Reasoning level")
                .chips()
                .size(ControlSize::Small)
                .options(levels.iter().map(|level| {
                    SegmentOption::new(level.key(), level.label()).disabled(locked.is_some())
                }))
                .selected(Some(current.key()))
                .on_select(move |id, window, cx| {
                    if let Some(level) = ThinkingLevel::from_key(id) {
                        on_select(level, window, cx)
                    }
                }),
        )
        .into_any_element()
}

/// A context window as the web shows it: `1M`, `200K`.
pub fn compact_tokens(tokens: u64) -> String {
    let (value, unit) = match tokens {
        t if t >= 1_000_000 => (t as f64 / 1_000_000.0, "M"),
        t if t >= 1_000 => (t as f64 / 1_000.0, "K"),
        t => return t.to_string(),
    };
    let text = format!("{value:.1}");
    format!("{}{unit}", text.trim_end_matches(".0"))
}

#[cfg(test)]
#[path = "tests/model_picker.rs"]
mod tests;
