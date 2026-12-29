use std::cell::Cell;

use gpui::{Pixels, TestAppContext};

use super::*;
use crate::theme::{Theme, ThemeId};

/// One section that fills a panel of `height`, and the height it was given.
struct Host {
    height: Pixels,
    body: Rc<Cell<Pixels>>,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let body = self.body.clone();
        let measure = canvas(
            move |bounds, _, _| body.set(bounds.size.height),
            |_, _, _, _| {},
        );
        div().w(px(200.)).h(self.height).child(
            PanelSections::new("sections", SectionsLayout::default()).section(
                Section::new("only", "")
                    .headerless()
                    .body(measure.size_full()),
            ),
        )
    }
}

/// The panel is measured while drawing, so the frame that uses the new height
/// has to be asked for.
#[gpui::test]
fn sections_follow_the_panel_height_without_input(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_global(Theme::new(ThemeId::NerveDark)));
    let body = Rc::new(Cell::new(px(0.)));
    let (host, cx) = cx.add_window_view(|_, _| Host {
        height: px(300.),
        body: body.clone(),
    });
    cx.run_until_parked();
    assert_eq!(body.get(), px(300.));

    host.update(cx, |host, cx| {
        host.height = px(500.);
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(body.get(), px(500.));
}
