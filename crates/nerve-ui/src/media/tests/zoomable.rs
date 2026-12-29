use std::cell::Cell;

use gpui::{Render, TestAppContext};

use super::*;
use crate::theme::{Theme, ThemeId};

/// Shows a loading overlay until it has content, as the file previews do.
struct Host {
    content: Option<Extent>,
    drawn: Rc<Cell<Option<Placement>>>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let media = ZoomableMedia::new("media", "Image").max_fit_scale(1.);
        let Some(content) = self.content else {
            return media.overlay(div());
        };
        let drawn = self.drawn.clone();
        media.content(content.width, content.height, move |placement, _, _| {
            drawn.set(Some(placement));
            div().into_any_element()
        })
    }
}

/// The viewport is measured while drawing, when gpui drops notifications: the
/// view has to ask for the frame that shows the result itself.
#[gpui::test]
fn content_that_arrives_after_loading_is_drawn_without_input(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_global(Theme::new(ThemeId::NerveDark)));
    let drawn = Rc::new(Cell::new(None));
    let (host, cx) = cx.add_window_view(|_, _| Host {
        content: None,
        drawn: drawn.clone(),
    });
    let viewport = cx.update(|window, _| window.viewport_size());

    let mut show = |width, height| {
        host.update(cx, |host, cx| {
            host.content = Some(Extent { width, height });
            cx.notify();
        });
        cx.run_until_parked();
        drawn.take().map(|placement: Placement| placement.size)
    };
    // One frame of loading, as when a small picture decodes at once.
    assert_eq!(show(100., 50.), Some(size(px(100.), px(50.))));
    // Another picture in the same view is fitted anew.
    let fitted = viewport.width - px(FIT_PADDING * 2.);
    assert_eq!(show(10_000., 100.).map(|size| size.width), Some(fitted));
}
