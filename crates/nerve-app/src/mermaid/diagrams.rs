//! Rendered diagrams for the session, keyed by source and theme: the SVG
//! (for download), its parsed tree, and rasters of it at a few scales. A
//! diagram renders once on a background thread; when a zoom settles, the
//! parsed tree is rasterized again at exactly the new scale (no layout),
//! and the closest raster stands in until it is ready.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{App, AppContext, Global, ParsedSvg, RenderImage, SharedString, SvgRenderer};
use nerve_ui::{ActiveTheme, ThemeId};

use super::render::{DiagramTheme, diagram_svg_renderer, error_summary, render_svg};

/// Diagrams kept; the least recently used beyond this are dropped.
const MAX_DIAGRAMS: usize = 48;
/// Rasters kept per diagram (the views showing it, and the last zoom).
const MAX_RASTERS: usize = 3;
/// gpui caps a raster's side at this many pixels.
const MAX_RASTER_SIDE: f32 = 8192.;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    theme: ThemeId,
    source: SharedString,
}

/// A diagram's state, for views.
#[derive(Clone)]
pub enum Diagram {
    Rendering,
    Ready(Arc<Rendered>),
    Failed(SharedString),
}

pub struct Rendered {
    pub svg: SharedString,
    tree: Arc<ParsedSvg>,
    /// Natural size in logical pixels.
    pub width: f32,
    pub height: f32,
    key: Key,
}

enum Raster {
    Pending,
    Ready(Arc<RenderImage>),
}

struct Entry {
    state: Diagram,
    /// By scale (`f32` bits; device pixels per unit), with last use.
    rasters: Vec<(u32, Raster, u64)>,
    used: u64,
}

pub struct Diagrams {
    renderer: SvgRenderer,
    entries: HashMap<Key, Entry>,
    clock: u64,
}

impl Global for Diagrams {}

fn diagrams(cx: &mut App) -> &mut Diagrams {
    if !cx.has_global::<Diagrams>() {
        cx.set_global(Diagrams {
            renderer: diagram_svg_renderer(),
            entries: HashMap::new(),
            clock: 0,
        });
    }
    cx.global_mut::<Diagrams>()
}

/// The diagram for `source` in the current theme, starting its render on
/// first use.
pub fn diagram(source: &SharedString, cx: &mut App) -> Diagram {
    let theme = cx.theme().clone();
    let key = Key {
        theme: theme.id,
        source: source.clone(),
    };
    let hub = diagrams(cx);
    hub.clock += 1;
    let clock = hub.clock;
    if let Some(entry) = hub.entries.get_mut(&key) {
        entry.used = clock;
        return entry.state.clone();
    }
    hub.entries.insert(
        key.clone(),
        Entry {
            state: Diagram::Rendering,
            rasters: Vec::new(),
            used: clock,
        },
    );
    evict(cx);
    let renderer = cx.global::<Diagrams>().renderer.clone();
    let diagram_theme = DiagramTheme::of(&theme);
    let task = cx.background_spawn({
        let source = key.source.clone();
        async move {
            let svg = render_svg(&source, &diagram_theme, &renderer)?;
            let size = svg_size(&svg).ok_or_else(|| anyhow::anyhow!("the diagram is empty"))?;
            // usvg logs a warning for each `normal` spacing on the root,
            // which is its default anyway.
            let parsed = svg.replacen("letter-spacing:normal;", "", 1).replacen(
                "word-spacing:normal;",
                "",
                1,
            );
            let tree = renderer
                .parse_svg(&crate::svg_files::without_files(parsed.as_bytes()))
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            anyhow::Ok((svg, tree, size))
        }
    });
    cx.spawn(async move |cx| {
        let result = task.await;
        cx.update(|cx| {
            let state = match result {
                Ok((svg, tree, size)) => Diagram::Ready(Arc::new(Rendered {
                    svg: svg.into(),
                    tree: Arc::new(tree),
                    width: size.0,
                    height: size.1,
                    key: key.clone(),
                })),
                Err(error) => {
                    tracing::debug!("mermaid render failed: {error:#}");
                    Diagram::Failed(error_summary(&error))
                }
            };
            if let Some(entry) = diagrams(cx).entries.get_mut(&key) {
                entry.state = state;
            }
            cx.refresh_windows();
        });
    })
    .detach();
    Diagram::Rendering
}

/// The size of the root `<svg>` (gpui's `ParsedSvg` hides the parsed one):
/// its `width` and `height`, or the `viewBox` size when merman makes the root
/// responsive (`width="100%"` and no height).
pub(super) fn svg_size(svg: &str) -> Option<(f32, f32)> {
    let start = svg.find("<svg")?;
    let tag = &svg[start..start + svg[start..].find('>')?];
    let attribute = |name: &str| -> Option<&str> {
        let at = tag.find(&format!(" {name}=\""))? + name.len() + 3;
        Some(&tag[at..at + tag[at..].find('"')?])
    };
    let length = |value: &str| -> Option<f32> {
        value
            .trim_end_matches("px")
            .parse::<f32>()
            .ok()
            .filter(|v| v.is_finite() && *v > 0.)
    };
    if let (Some(width), Some(height)) = (attribute("width"), attribute("height")) {
        return Some((length(width)?, length(height)?));
    }
    let mut view_box = attribute("viewBox")?.split_whitespace().skip(2);
    Some((length(view_box.next()?)?, length(view_box.next()?)?))
}

impl Rendered {
    /// A raster for drawing the diagram at `scale` device pixels per unit,
    /// and whether it is exactly that scale. Once `settled` (no zoom for a
    /// moment) the exact scale is rasterized from the parsed tree; until it
    /// is ready, and during a zoom gesture, the closest ready raster stands
    /// in. `None` until the first raster is ready.
    pub fn image(
        self: &Arc<Self>,
        scale: f32,
        settled: bool,
        cx: &mut App,
    ) -> Option<(Arc<RenderImage>, bool)> {
        let max = MAX_RASTER_SIDE / self.width.max(self.height).max(1.);
        let scale = scale.clamp(0.01, max.max(0.01));
        let key = scale.to_bits();
        let hub = diagrams(cx);
        hub.clock += 1;
        let clock = hub.clock;
        let entry = hub.entries.get_mut(&self.key)?;
        entry.used = clock;
        let mut exact = None;
        let mut pending = false;
        for (k, raster, used) in &mut entry.rasters {
            if *k == key {
                *used = clock;
                match raster {
                    Raster::Ready(image) => exact = Some(image.clone()),
                    Raster::Pending => pending = true,
                }
            }
        }
        if let Some(image) = exact {
            return Some((image, true));
        }
        // Closest by ratio, preferring larger (downscaling looks better).
        let stand_in = entry
            .rasters
            .iter()
            .filter_map(|(k, raster, _)| match raster {
                Raster::Ready(image) => {
                    let ratio = (f32::from_bits(*k) / scale).ln();
                    Some((ratio.abs() - if ratio > 0. { 0.01 } else { 0. }, image))
                }
                Raster::Pending => None,
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, image)| image.clone());
        let nothing_coming = stand_in.is_none()
            && !entry
                .rasters
                .iter()
                .any(|(_, r, _)| matches!(r, Raster::Pending));
        if !pending && (settled || nothing_coming) {
            entry.rasters.push((key, Raster::Pending, clock));
            self.rasterize(key, scale, cx);
        }
        stand_in.map(|image| (image, false))
    }

    fn rasterize(self: &Arc<Self>, key: u32, scale: f32, cx: &mut App) {
        let renderer = cx.global::<Diagrams>().renderer.clone();
        let tree = self.tree.clone();
        // `render_parsed` draws at twice the scale it is given.
        let task = cx.background_spawn(async move { renderer.render_parsed(&tree, scale / 2.) });
        let entry_key = self.key.clone();
        cx.spawn(async move |cx| {
            let result = task.await;
            cx.update(|cx| {
                let hub = diagrams(cx);
                let Some(entry) = hub.entries.get_mut(&entry_key) else {
                    return;
                };
                match result {
                    Ok(image) => {
                        if let Some(slot) = entry.rasters.iter_mut().find(|(k, ..)| *k == key) {
                            slot.1 = Raster::Ready(image);
                        }
                    }
                    Err(error) => {
                        tracing::debug!("mermaid raster failed: {error}");
                        entry.rasters.retain(|(k, ..)| *k != key);
                    }
                }
                let dropped = trim_rasters(entry);
                for image in dropped {
                    cx.drop_image(image, None);
                }
                cx.refresh_windows();
            });
        })
        .detach();
    }
}

/// Drops the least recently used ready rasters beyond [`MAX_RASTERS`].
fn trim_rasters(entry: &mut Entry) -> Vec<Arc<RenderImage>> {
    let mut dropped = Vec::new();
    while entry
        .rasters
        .iter()
        .filter(|(_, r, _)| matches!(r, Raster::Ready(_)))
        .count()
        > MAX_RASTERS
    {
        let Some(oldest) = entry
            .rasters
            .iter()
            .enumerate()
            .filter(|(_, (_, r, _))| matches!(r, Raster::Ready(_)))
            .min_by_key(|(_, (_, _, used))| *used)
            .map(|(ix, _)| ix)
        else {
            break;
        };
        if let (_, Raster::Ready(image), _) = entry.rasters.remove(oldest) {
            dropped.push(image);
        }
    }
    dropped
}

fn evict(cx: &mut App) {
    let hub = diagrams(cx);
    let mut dropped = Vec::new();
    while hub.entries.len() > MAX_DIAGRAMS {
        let Some(oldest) = hub
            .entries
            .iter()
            .min_by_key(|(_, e)| e.used)
            .map(|(k, _)| k.clone())
        else {
            break;
        };
        if let Some(entry) = hub.entries.remove(&oldest) {
            dropped.extend(entry.rasters.into_iter().filter_map(|(_, r, _)| match r {
                Raster::Ready(image) => Some(image),
                Raster::Pending => None,
            }));
        }
    }
    for image in dropped {
        cx.drop_image(image, None);
    }
}

#[cfg(test)]
#[path = "tests/diagrams.rs"]
mod tests;
