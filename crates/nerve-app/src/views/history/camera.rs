//! Moving around the graph: pan, zoom, and what keeps a card in view.

use std::time::Duration;

use gpui::{Context, Point, Window, point};
use nerve_ui::motion::{BAR_GROW, ENTER, Tween};
use web_time::Instant;

use super::HistoryPane;
use super::layout::{Item, WIDTH, extent};

/// The zoom range, as shown.
pub(super) const MIN_ZOOM: f32 = 0.5;
pub(super) const MAX_ZOOM: f32 = 1.4;
/// Below this the whole graph is not worth showing at first.
const READABLE: f32 = 0.8;
/// How long the zoom level stays up after a zoom, as in the previews.
pub(super) const LEVEL: Duration = Duration::from_millis(1200);
/// Room for the toolbars at the top and at the right.
const TOP: f32 = 52.;
const RIGHT: f32 = 60.;

/// A move of the view under way.
pub(super) struct Glide {
    from: (Point<f32>, f32),
    to: (Point<f32>, f32),
    tween: Tween,
}

/// A box as it is on screen.
pub(super) struct Placed {
    pub item: Item,
    /// Pixels an open card is taller than a closed one.
    pub extra: f32,
    /// Pixels the open cards above push it down, so they cover nothing.
    pub down: f32,
}

impl HistoryPane {
    pub(super) fn view_size(&self) -> (f32, f32) {
        (self.view.size.width.into(), self.view.size.height.into())
    }

    fn view_to(&mut self, pan: Point<f32>, zoom: f32, cx: &mut Context<Self>) {
        self.glide = Some(Glide {
            from: (self.pan, self.zoom),
            to: (pan, zoom),
            tween: Tween::at(0.),
        });
        cx.notify();
    }

    /// The pan and zoom under way or at rest.
    fn target(&self) -> (Point<f32>, f32) {
        (self.glide.as_ref()).map_or((self.pan, self.zoom), |glide| glide.to)
    }

    /// The zoom under way or at rest, where 1 is the interface's own size.
    pub(super) fn level(&self) -> f32 {
        self.target().1 / self.unit
    }

    fn fitted(&self) -> (Point<f32>, f32) {
        let (w, h) = extent(&self.items());
        let (vw, vh) = self.view_size();
        let zoom = ((vw - 40.) / w)
            .min((vh - 60.) / h)
            .clamp(MIN_ZOOM * self.unit, self.unit);
        let top = ((vh - h * zoom) / 2.).clamp(20., 48.);
        (point((vw - w * zoom) / 2., top), zoom)
    }

    pub(super) fn fit(&mut self, cx: &mut Context<Self>) {
        let (pan, zoom) = self.fitted();
        self.view_to(pan, zoom, cx);
        self.show_level(cx);
    }

    /// Opens with everything visible if the text stays readable, or else
    /// around the card in question.
    pub(super) fn first_view(&mut self, cx: &mut Context<Self>) {
        self.placed = true;
        self.glide = None;
        (self.pan, self.zoom) = self.fitted();
        if self.zoom < READABLE * self.unit {
            self.zoom = self.unit;
            if let Some(card) = self.picked.or(self.here) {
                self.centre(card);
            }
        }
        cx.notify();
    }

    fn centre(&mut self, card: usize) {
        let (vw, vh) = self.view_size();
        let items = self.items();
        let Some(item) = items.iter().find(|i| i.card == card) else {
            return;
        };
        let (w, h) = extent(&items);
        let (w, h, zoom) = (w * self.zoom, h * self.zoom, self.zoom);
        // No further than the edges of the graph.
        let axis = |view: f32, at: f32, size: f32, start: f32| {
            if start + size + 20. <= view {
                ((view - size) / 2.).max(start)
            } else {
                (view / 2. - at).clamp(view - size - 48., start)
            }
        };
        self.pan = point(
            axis(vw, (item.x + WIDTH / 2.) * zoom, w, 20.),
            // Read from the top: a short graph starts there.
            axis(vh, (item.y + item.height / 2.) * zoom, h, 48.).min(48.),
        );
    }

    /// Changes what the graph shows without moving `card` on screen: a new
    /// branch may take a column to the left of everything.
    pub(super) fn hold_still(&mut self, card: Option<usize>, change: impl FnOnce(&mut Self)) {
        let place = |this: &Self| {
            (this.items().iter())
                .find(|i| Some(i.card) == card && i.folded == 0)
                .map(|i| point(i.x, i.y))
        };
        let before = place(self);
        change(self);
        if let Some((from, to)) = before.zip(place(self)) {
            let by = point((from.x - to.x) * self.zoom, (from.y - to.y) * self.zoom);
            self.pan += by;
            if let Some(glide) = &mut self.glide {
                glide.from.0 += by;
                glide.to.0 += by;
            }
        }
    }

    /// Shows the zoom level for a moment.
    fn show_level(&mut self, cx: &mut Context<Self>) {
        self.zoomed = Some(Instant::now());
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(LEVEL + Duration::from_millis(50))
                .await;
            this.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();
        cx.notify();
    }

    /// Zooms to `zoom` around `at`, a point of the view.
    pub(super) fn zoom_to(
        &mut self,
        zoom: f32,
        at: Point<f32>,
        glide: bool,
        cx: &mut Context<Self>,
    ) {
        let (pan, from) = self.target();
        let zoom = zoom.clamp(MIN_ZOOM * self.unit, MAX_ZOOM * self.unit);
        let k = zoom / from;
        let pan = point(at.x - (at.x - pan.x) * k, at.y - (at.y - pan.y) * k);
        if glide {
            self.view_to(pan, zoom, cx);
        } else {
            self.glide = None;
            (self.pan, self.zoom) = (pan, zoom);
        }
        self.show_level(cx);
    }

    /// Zooms around the card in question while it is on screen.
    pub(super) fn zoom_by(&mut self, k: f32, cx: &mut Context<Self>) {
        let (w, h) = self.view_size();
        let card = self.picked.or(self.here);
        let at = (self.items().iter())
            .find(|i| Some(i.card) == card)
            .map(|i| {
                let (x, y) = (i.x + WIDTH / 2., i.y + i.height / 2.);
                point(self.pan.x + x * self.zoom, self.pan.y + y * self.zoom)
            })
            .filter(|p| p.x > 0. && p.y > 0. && p.x < w && p.y < h);
        let zoom = self.target().1 * k;
        self.zoom_to(zoom, at.unwrap_or(point(w / 2., h / 2.)), true, cx);
    }

    pub(super) fn actual_size(&mut self, cx: &mut Context<Self>) {
        self.zoom_by(1. / self.level(), cx);
    }

    /// Moves the view with the pointer, keeping a part of the graph in it.
    pub(super) fn pan_by(&mut self, dx: f32, dy: f32, cx: &mut Context<Self>) {
        let (w, h) = extent(&self.items());
        let (vw, vh) = self.view_size();
        self.glide = None;
        let (left, top) = (120. - w * self.zoom, 80. - h * self.zoom);
        self.pan.x = (self.pan.x + dx).clamp(left, (vw - 120.).max(left));
        self.pan.y = (self.pan.y + dy).clamp(top, (vh - 80.).max(top));
        cx.notify();
    }

    /// Moves the view only when the card is not fully in it.
    pub(super) fn uncover(&mut self, card: usize, cx: &mut Context<Self>) {
        cx.notify();
        let (vw, vh) = self.view_size();
        let items = self.items();
        let Some(item) = items.iter().find(|i| i.card == card) else {
            return;
        };
        let (pan, zoom) = self.target();
        let y = pan.y + item.y * zoom;
        let (mut wide, mut tall) = (WIDTH * zoom, item.height * zoom);
        if self.opened == Some(card) {
            tall = self.full.get(&card).copied().unwrap_or(tall).max(tall);
            wide = self.open_width();
        }
        // An open card is wider than a small one, from its middle.
        let x = pan.x + item.x * zoom - (wide - WIDTH * zoom) / 2.;
        if x < 10. || y < TOP || x + wide > vw - 10. || y + tall > vh - 10. {
            let to = point(
                pan.x + x.clamp(16., (vw - wide - RIGHT).max(16.)) - x,
                pan.y + y.clamp(TOP, (vh - tall - 16.).max(TOP)) - y,
            );
            self.view_to(to, zoom, cx);
        }
    }

    /// An open card has readable text at any zoom.
    pub(super) fn open_width(&self) -> f32 {
        WIDTH * self.zoom.max(self.unit)
    }

    /// The moving parts for this frame.
    pub(super) fn step_motion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The graph follows the interface's zoom.
        let unit = f32::from(window.rem_size()) / 16.;
        if unit != self.unit {
            self.unit = unit;
            self.placed = false;
            self.full.clear();
        }
        let (now, still) = (Instant::now(), cx.reduce_motion());
        let mut moving = false;
        if let Some(glide) = &mut self.glide {
            let frame = glide.tween.frame(now, 1., BAR_GROW, ENTER, still);
            let ((from, zoom), (to, to_zoom), t) = (glide.from, glide.to, frame.value);
            self.pan = point(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t);
            self.zoom = zoom + (to_zoom - zoom) * t;
            moving |= frame.animating;
            if !frame.animating {
                self.glide = None;
            }
        }
        if let Some(card) = self.opened {
            self.tweens.entry(card).or_insert_with(|| Tween::at(0.));
        }
        self.open_part.clear();
        for (card, tween) in &mut self.tweens {
            // Opens once its full height is known.
            let open = self.opened == Some(*card) && self.full.contains_key(card);
            let to = if open { 1. } else { 0. };
            let frame = tween.frame(now, to, BAR_GROW, ENTER, still);
            moving |= frame.animating;
            self.open_part.insert(*card, frame.value);
        }
        let (opened, parts) = (self.opened, &self.open_part);
        self.tweens
            .retain(|card, _| opened == Some(*card) || parts[card] > 0.);
        if moving {
            nerve_ui::perf_count!("history.animation_frame");
            window.request_animation_frame();
        }
    }

    pub(super) fn placed(&self) -> Vec<Placed> {
        let extra = |item: &Item| {
            let part = self.open_part.get(&item.card).copied().unwrap_or(0.);
            let full = self.full.get(&item.card).copied().unwrap_or(0.);
            if item.folded > 0 {
                return 0.;
            }
            (full - item.height * self.zoom).max(0.) * part
        };
        let items = self.items();
        let open: Vec<(f32, f32)> = (items.iter())
            .map(|item| (item.y, extra(item)))
            .filter(|(_, extra)| *extra > 0.)
            .collect();
        items
            .into_iter()
            .map(|item| Placed {
                extra: extra(&item),
                down: (open.iter().filter(|(y, _)| *y < item.y))
                    .map(|(_, extra)| extra)
                    .sum(),
                item,
            })
            .collect()
    }
}
