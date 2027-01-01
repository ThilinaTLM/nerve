use std::rc::Rc;

use gpui::{Entity, Focusable as _, Modifiers, MouseButton, TestAppContext, VisualTestContext};

use super::*;
use crate::icon::IconName;
use crate::label::TextColor;
use crate::text_atoms::LiveLabel;

/// `@word.ext` tokens, named after what follows the last slash.
fn mentions(text: &str) -> Vec<Atom> {
    let mut at = 0;
    let mut found = Vec::new();
    for word in text.split(' ') {
        if word.starts_with('@') && word.contains('.') {
            found.push(Atom {
                range: at..at + word.len(),
                label: word.rsplit('/').next().unwrap_or(word).to_string().into(),
                icon: IconName::File,
                icon_color: TextColor::Muted,
                title: Some(word[1..].to_string().into()),
                live: None,
            });
        }
        at += word.len() + 1;
    }
    found
}

fn field<'a>(
    cx: &'a mut TestAppContext,
    text: &'static str,
) -> (Entity<TextArea>, &'a mut VisualTestContext) {
    cx.update(|cx| {
        crate::theme::set_theme(crate::theme::ThemeId::ALL[0], cx);
        super::super::bind_keys(cx);
    });
    let (area, cx) = cx.add_window_view(|_, cx| {
        let mut area = TextArea::new(cx).edit_chips_as_text();
        area.set_atom_recognizer(Rc::new(mentions), cx);
        area.load_document(text, cx);
        area
    });
    cx.update(|window, cx| window.focus(&area.focus_handle(cx), cx));
    cx.run_until_parked();
    (area, cx)
}

fn chips(area: &Entity<TextArea>, cx: &VisualTestContext) -> Vec<Range<usize>> {
    area.read_with(cx, |a, _| a.atoms.iter().map(|a| a.range.clone()).collect())
}

fn click(at: Point<Pixels>, count: usize, cx: &mut VisualTestContext) {
    cx.simulate_event(MouseDownEvent {
        position: at,
        button: MouseButton::Left,
        click_count: count,
        ..Default::default()
    });
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
}

#[gpui::test]
fn a_double_click_opens_the_text_and_leaving_it_closes_it(cx: &mut TestAppContext) {
    let (area, cx) = field(cx, "@src/a.rs now");
    assert_eq!(chips(&area, cx), vec![0..9]);
    let at = area.read_with(cx, |a, _| a.layout.as_ref().unwrap().chips[0].1.center());
    click(at, 1, cx);
    area.read_with(cx, |a, _| assert_eq!(a.selected_range(), 0..9));
    click(at, 2, cx);
    assert!(chips(&area, cx).is_empty());
    area.read_with(cx, |a, _| assert_eq!(a.selected_range(), 9..9));

    cx.simulate_keystrokes("backspace backspace");
    cx.simulate_input("md");
    assert!(chips(&area, cx).is_empty(), "still being edited");
    cx.simulate_keystrokes("right right");
    area.read_with(cx, |a, _| assert_eq!(a.text(), "@src/a.md now"));
    assert_eq!(chips(&area, cx), vec![0..9]);
}

#[gpui::test]
fn f2_and_escape_switch_without_an_undo_step(cx: &mut TestAppContext) {
    let (area, cx) = field(cx, "see @a.rs");
    cx.simulate_keystrokes("f2");
    assert!(chips(&area, cx).is_empty());
    cx.simulate_keystrokes("escape");
    assert_eq!(chips(&area, cx), vec![4..9]);
    cx.simulate_keystrokes("f2 f2");
    assert_eq!(chips(&area, cx), vec![4..9]);
    area.read_with(cx, |a, _| assert!(!a.available().undo));
}

#[gpui::test]
fn typed_mentions_become_chips_and_other_words_do_not(cx: &mut TestAppContext) {
    let (area, cx) = field(cx, "");
    cx.simulate_input("@alice @b.rs");
    assert!(chips(&area, cx).is_empty());
    cx.simulate_input(" ");
    assert_eq!(chips(&area, cx), vec![7..12]);
    // Undo brings back the text before it, not a half-open chip.
    cx.simulate_keystrokes(crate::secondary!("z"));
    area.read_with(cx, |a, _| assert_eq!(a.text(), "@alice @b.rs"));
}

#[gpui::test]
fn new_labels_leave_an_open_mention_open(cx: &mut TestAppContext) {
    let (area, cx) = field(cx, "@a.rs @b.rs");
    cx.simulate_keystrokes("f2");
    area.update(cx, |a, cx| a.set_atom_recognizer(Rc::new(mentions), cx));
    assert_eq!(chips(&area, cx), vec![0..5]);
}

#[gpui::test]
fn losing_the_focus_ends_the_edit(cx: &mut TestAppContext) {
    let (area, cx) = field(cx, "see @a.rs");
    cx.update(|window, _| window.activate_window());
    cx.simulate_keystrokes("f2");
    let other = cx.update(|_, cx| cx.focus_handle());
    cx.update(|window, cx| window.focus(&other, cx));
    cx.run_until_parked();
    assert_eq!(chips(&area, cx), vec![4..9]);
}

#[gpui::test]
fn a_live_chip_keeps_its_width_while_its_label_changes(cx: &mut TestAppContext) {
    let (_, cx) = field(cx, "");
    let chip = |label: &'static str, detail: &'static str| Atom {
        range: 0..0,
        label: label.into(),
        icon: IconName::Mic,
        icon_color: TextColor::Muted,
        title: None,
        live: Some(LiveLabel {
            detail: detail.into(),
            widest: ("Listening".into(), "0:00".into()),
        }),
    };
    let states = [
        chip("Starting", ""),
        chip("Listening", "0:01"),
        chip("Transcribing", ""),
    ];
    let widths = cx.update(|window, _| {
        labels(&states, &window.text_style(), None, window)
            .iter()
            .map(|label| label.width)
            .collect::<Vec<_>>()
    });
    assert_eq!(widths, vec![widths[0]; 3]);
}
