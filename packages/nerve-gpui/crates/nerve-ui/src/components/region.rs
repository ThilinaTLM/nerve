//! Parts of a view that render on their own.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, AnyView, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Pixels,
    Render, Size, StyleRefinement, Styled as _, Subscription, WeakEntity, Window, canvas, div,
};

use super::cached_view::cached_view;

type RenderRegion<V> = fn(&mut V, &mut Window, &mut Context<V>) -> AnyElement;

/// A part of the view `V`, drawn as its own view so that it can be cached.
///
/// It renders with `V`'s state and listeners, and again whenever `V` is
/// notified. Draws for other reasons (another part of `V`, the rest of the
/// window) replay it. Use it for a part that changes with `V` as a whole; a
/// part with state of its own should be a view.
pub struct Region<V> {
    owner: WeakEntity<V>,
    #[cfg_attr(not(feature = "render-count"), allow(dead_code))]
    name: &'static str,
    render: RenderRegion<V>,
    _observe: Subscription,
}

impl<V: 'static> Region<V> {
    /// `name` identifies the region in render counts.
    pub fn new(name: &'static str, render: RenderRegion<V>, cx: &mut Context<V>) -> Entity<Self> {
        let owner = cx.entity();
        cx.new(|cx| Self {
            owner: owner.downgrade(),
            name,
            render,
            _observe: cx.observe(&owner, |_, _, cx| cx.notify()),
        })
    }
}

impl<V: 'static> Render for Region<V> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::perf_rendered!(self.name);
        self.owner
            .update(cx, |owner, cx| (self.render)(owner, window, cx))
            .unwrap_or_else(|_| div().into_any_element())
    }
}

/// Embeds a view as wide as its parent and as tall as its content, cached
/// while it does not change.
///
/// A cached view needs a definite height, so after each change the view is
/// drawn uncached once and measured. Its height must depend only on what
/// notifies it, the width, and the window's size and rem size.
pub struct FitHeight {
    view: AnyView,
    fitted: Rc<Cell<Option<Fitted>>>,
    _observe: Subscription,
}

#[derive(Clone, Copy, PartialEq)]
struct Fitted {
    size: Size<Pixels>,
    window: Size<Pixels>,
    rem: Pixels,
}

impl FitHeight {
    /// Create it in the view that embeds `view`.
    pub fn new<V: Render, P: 'static>(view: &Entity<V>, cx: &mut Context<P>) -> Self {
        let fitted = Rc::new(Cell::new(None));
        let changed = fitted.clone();
        Self {
            view: view.clone().into(),
            fitted,
            _observe: cx.observe(view, move |_, _, _| changed.set(None)),
        }
    }

    pub fn element(&self, window: &Window) -> AnyElement {
        let key = (window.viewport_size(), window.rem_size());
        let fitted = self.fitted.get().filter(|f| (f.window, f.rem) == key);
        let container = div().relative().w_full().flex_none();
        let slot = self.fitted.clone();
        match fitted {
            Some(fitted) => {
                let mut style = StyleRefinement::default().w_full();
                style.size.height = Some(fitted.size.height.into());
                container
                    .child(cached_view(self.view.clone(), style, window))
                    .child(
                        canvas(
                            move |bounds, window, _| {
                                if bounds.size.width != fitted.size.width {
                                    slot.set(None);
                                    window.request_animation_frame();
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
            }
            None => container.child(self.view.clone()).child(
                canvas(
                    move |bounds, _, _| {
                        slot.set(Some(Fitted {
                            size: bounds.size,
                            window: key.0,
                            rem: key.1,
                        }));
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            ),
        }
        .into_any_element()
    }
}

#[cfg(test)]
#[path = "tests/region.rs"]
mod tests;
