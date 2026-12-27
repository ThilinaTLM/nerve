//! The tracked sample: two ways to show a list of reminders. It opens when no
//! mock is named and shows what a mock file looks like.

use nerve_lab::prelude::*;

pub fn mock() -> Mock {
    Mock::new("Sample", Slot::RightDock, build)
        .option("a", "A: Rows")
        .option("b", "B: Cards")
        .state("normal", "Normal")
        .state("empty", "Empty")
}

fn build(scene: &Scene, _window: &mut Window, cx: &mut App) -> AnyView {
    let cards = scene.option == "b";
    let items = match scene.state {
        "empty" => Vec::new(),
        _ => vec![
            ("Rotate the staging keys", false),
            ("Ask about the invoice rounding on very large orders", false),
            ("Send the release notes", true),
        ],
    };
    cx.new(|_| Reminders { cards, items }).into()
}

struct Reminders {
    cards: bool,
    items: Vec<(&'static str, bool)>,
}

impl Render for Reminders {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.theme().colors.clone();
        let cards = self.cards;
        let rows = self.items.iter().enumerate().map(|(ix, (text, done))| {
            h_flex()
                .gap_2()
                .p_2()
                .when(cards, |el| {
                    el.border_1()
                        .border_color(c.border.default)
                        .rounded(radius::LG)
                        .bg(c.surface.card)
                })
                .child(
                    IconButton::new(
                        ("done", ix),
                        if *done {
                            IconName::CircleCheck
                        } else {
                            IconName::Circle
                        },
                        format!("Done: {text}"),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.items[ix].1 = !this.items[ix].1;
                        cx.notify();
                    })),
                )
                .child(div().flex_1().min_w_0().child(Label::new(*text).color(
                    if *done {
                        TextColor::Muted
                    } else {
                        TextColor::Default
                    },
                )))
        });
        v_flex()
            .size_full()
            .child(PanelHeader::new("Reminders").count(self.items.len().to_string()))
            .map(|el| {
                if self.items.is_empty() {
                    el.child(EmptyState::new("No reminders", "Add one to see it here."))
                } else {
                    el.child(
                        v_flex()
                            .px_2()
                            .when(cards, |el| el.gap_2())
                            .children(rows.collect::<Vec<_>>()),
                    )
                }
            })
    }
}
