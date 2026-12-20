//! Sizing rules of a vertical stack of sections, in logical pixels: a port
//! of the web's `panel-split-sizing.ts`. One pure calculation yields every
//! height at once, so a change (toggle, content, divider) moves all sections
//! together.
//!
//! - A collapsed section is exactly its header.
//! - One open section fills the remaining height: the one with the highest
//!   `fill` priority (default: the lowest section). Collapsed headers below
//!   it stack at the bottom.
//! - Every other open section is automatic (fits its content, up to its
//!   `auto_max_share`) or has the height the user dragged.
//! - When height runs short the filling section keeps its minimum: the other
//!   sections give, from the top down, until their own minimum.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// One section of a stack, top to bottom in slice order.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionSizing {
    /// Stable key; also the key in [`SectionsLayout`].
    pub id: String,
    /// False keeps the section always open.
    pub collapsible: bool,
    /// Starts collapsed until the layout says otherwise.
    pub default_collapsed: bool,
    /// Smallest height while open.
    pub min_px: f32,
    /// Cap of the automatic height as a share (0..1) of the available height.
    pub auto_max_share: f32,
    /// The open section with the highest priority fills the rest. Default: its index.
    pub fill: Option<i32>,
    /// Height of the always-visible header; the height while collapsed.
    pub header_px: f32,
    /// Lets the automatic height go below `min_px` when the content is shorter.
    pub fit_content: bool,
}

impl SectionSizing {
    pub fn new(id: impl Into<String>, min_px: f32) -> Self {
        Self {
            id: id.into(),
            collapsible: true,
            default_collapsed: false,
            min_px,
            auto_max_share: 1.,
            fill: None,
            header_px: 0.,
            fit_content: false,
        }
    }
}

/// Plain serializable layout state, owned by the consumer. Absent entries
/// mean the section default (`default_collapsed`, automatic size).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SectionsLayout {
    /// Collapsed flag per section id.
    #[serde(default)]
    pub collapsed: BTreeMap<String, bool>,
    /// Manual height per section id as a share (0..1) of the available height.
    #[serde(default)]
    pub sizes: BTreeMap<String, f32>,
}

impl SectionsLayout {
    /// A layout with one section's collapsed flag set.
    pub fn with_collapsed(&self, id: &str, collapsed: bool) -> Self {
        let mut next = self.clone();
        next.collapsed.insert(id.to_string(), collapsed);
        next
    }

    /// A layout with one section's manual size set; `None` makes it automatic.
    pub fn with_size(&self, id: &str, size: Option<f32>) -> Self {
        let mut next = self.clone();
        match size {
            Some(size) => next.sizes.insert(id.to_string(), size),
            None => next.sizes.remove(id),
        };
        next
    }
}

pub fn is_open(section: &SectionSizing, layout: &SectionsLayout) -> bool {
    if !section.collapsible {
        return true;
    }
    !layout
        .collapsed
        .get(&section.id)
        .copied()
        .unwrap_or(section.default_collapsed)
}

/// Index of the section that takes the remaining height; `None` when
/// nothing is open.
pub fn filling_index(sections: &[SectionSizing], layout: &SectionsLayout) -> Option<usize> {
    let mut best = None;
    let mut best_priority = i64::MIN;
    for (index, section) in sections.iter().enumerate() {
        if !is_open(section, layout) {
            continue;
        }
        let priority = section.fill.map_or(index as i64, i64::from);
        if priority >= best_priority {
            best = Some(index);
            best_priority = priority;
        }
    }
    best
}

fn clamp(value: f32, min: f32, max: f32) -> f32 {
    value.max(min).min(max.max(min))
}

/// Heights of all sections. `content_px` is the natural height per section,
/// header included, in the same order; 0 (or missing) while unknown.
pub fn section_heights(
    sections: &[SectionSizing],
    layout: &SectionsLayout,
    total_px: f32,
    content_px: &[f32],
) -> Vec<f32> {
    let total = total_px.max(0.);
    let filler = filling_index(sections, layout);

    let mut sized: Vec<f32> = sections
        .iter()
        .enumerate()
        .map(|(i, s)| {
            if !is_open(s, layout) {
                return s.header_px;
            }
            if let Some(manual) = layout.sizes.get(&s.id) {
                return s.min_px.max(manual * total);
            }
            let content = content_px.get(i).copied().unwrap_or(0.);
            let natural = if content > 0. { content } else { s.min_px };
            let lower = if s.fit_content {
                s.min_px.min(natural)
            } else {
                s.min_px
            };
            clamp(natural, lower, s.auto_max_share * total)
        })
        .collect();
    let Some(filler) = filler else {
        return fit(sized, total);
    };

    let others: Vec<usize> = (0..sized.len()).filter(|&i| i != filler).collect();
    let used = |sized: &[f32]| others.iter().map(|&i| sized[i]).sum::<f32>();
    let mut shortfall = sections[filler].min_px - (total - used(&sized));
    for &i in &others {
        if shortfall <= 0. {
            break;
        }
        let give = shortfall.min(sized[i] - minimum_of(&sections[i], sized[i], layout));
        if give > 0. {
            sized[i] -= give;
            shortfall -= give;
        }
    }
    sized[filler] = (total - used(&sized)).max(0.);
    fit(sized, total)
}

/// What a section gives up to: nothing while collapsed, else its minimum.
fn minimum_of(section: &SectionSizing, sized: f32, layout: &SectionsLayout) -> f32 {
    if is_open(section, layout) {
        section.min_px.min(sized)
    } else {
        sized
    }
}

/// Too little height for the minimums: shrink from the bottom up to fit exactly.
fn fit(mut heights: Vec<f32>, total: f32) -> Vec<f32> {
    let mut over = heights.iter().sum::<f32>() - total;
    for h in heights.iter_mut().rev() {
        if over <= 0. {
            break;
        }
        let give = over.min(*h);
        *h -= give;
        over -= give;
    }
    heights
}

/// The divider below `index` resizes the section above it, which must be
/// open and not the one filling the panel (its height is what remains).
pub fn is_divider_draggable(
    sections: &[SectionSizing],
    layout: &SectionsLayout,
    index: usize,
) -> bool {
    let Some(section) = sections.get(index) else {
        return false;
    };
    if !is_open(section, layout) {
        return false;
    }
    filling_index(sections, layout).is_some_and(|filler| filler != index)
}

/// The manual size a drag to `height_px` stands for, as a share of the total.
pub fn size_for(height_px: f32, total_px: f32) -> Option<f32> {
    (total_px > 0.).then(|| (height_px / total_px).clamp(0.05, 0.9))
}

#[cfg(test)]
#[path = "tests/panel_sections_sizing.rs"]
mod tests;
