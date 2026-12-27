use super::*;

#[test]
fn word_movement_skips_whitespace_and_punctuation_groups() {
    let text = "fn  main() {}";
    assert_eq!(next_word_end(text, 0), 2);
    assert_eq!(next_word_end(text, 2), 8);
    assert_eq!(next_word_end(text, 8), 10);
    assert_eq!(previous_word_start(text, 8), 4);
    assert_eq!(previous_word_start(text, 4), 0);
    assert_eq!(previous_word_start(text, 0), 0);
}

#[test]
fn lines_and_graphemes() {
    let text = "ab\ncé🙂\n";
    // Bytes: a b \n c é(2) 🙂(4) \n
    assert_eq!(line_start(text, 6), 3);
    assert_eq!(line_end(text, 3), 10);
    assert_eq!(next_grapheme(text, 4), 6);
    assert_eq!(next_grapheme(text, 6), 10);
    assert_eq!(previous_grapheme(text, 10), 6);
}

#[test]
fn utf16_round_trip() {
    let text = "e🙂漢";
    assert_eq!(offset_to_utf16(text, text.len()), 4);
    assert_eq!(range_from_utf16(text, &(1..3)), 1..5);
    assert_eq!(range_to_utf16(text, &(1..5)), 1..3);
}

#[test]
fn slices_runs_per_line() {
    let font = gpui::font("Outfit");
    let run = |len| TextRun {
        len,
        font: font.clone(),
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let sliced = slice_runs(&[run(3), run(4), run(5)], 2..9);
    assert_eq!(
        sliced.iter().map(|r| r.len).collect::<Vec<_>>(),
        vec![1, 4, 2]
    );
}

#[test]
fn builds_runs_from_highlights_and_marked_text() {
    let base = TextRun {
        len: 0,
        font: gpui::font("Outfit"),
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let red = HighlightStyle {
        color: Some(gpui::red()),
        ..Default::default()
    };
    let bg = HighlightStyle {
        background_color: Some(gpui::blue()),
        ..Default::default()
    };
    let text = "/cmd hi @file é";
    // Overlapping highlights, one invalid (splits é), one past the end.
    let runs = build_runs(
        text,
        &base,
        &[(0..4, red), (2..13, bg), (14..15, red), (10..99, red)],
        Some(&(5..7)),
    );
    let lens: Vec<_> = runs.iter().map(|r| r.len).collect();
    assert_eq!(lens, vec![2, 2, 1, 2, 6, 3]);
    assert_eq!(lens.iter().sum::<usize>(), text.len());
    assert_eq!(runs[0].color, gpui::red());
    assert_eq!(runs[1].background_color, Some(gpui::blue()));
    assert_eq!(runs[1].color, gpui::red());
    assert!(runs[3].underline.is_some());
    assert_eq!(runs[5].background_color, None);
    // Empty text keeps one empty run for shaping.
    assert_eq!(build_runs("", &base, &[], None).len(), 1);
}

#[test]
fn snaps_ranges_to_char_boundaries() {
    let text = "aé🙂";
    assert_eq!(snap_range(text, 2..4), 1..7);
    assert_eq!(snap_range(text, 5..99), 3..7);
    let (start, end) = (9, 3);
    assert_eq!(snap_range(text, start..end), 3..3);
}

#[test]
fn anchor_follows_edits_before_it() {
    // Typing before the anchor shifts it, typing at it leaves it before the
    // new text, and replacing across it collapses it to the edit's start.
    assert_eq!(map_anchor(10, &(2..2), 3), 13);
    assert_eq!(map_anchor(10, &(10..10), 3), 10);
    assert_eq!(map_anchor(10, &(12..12), 3), 10);
    assert_eq!(map_anchor(10, &(2..6), 1), 7);
    assert_eq!(map_anchor(10, &(8..12), 0), 8);
    assert_eq!(map_anchor(10, &(10..12), 0), 10);
    assert_eq!(map_anchor(10, &(4..10), 0), 4);
}

#[test]
fn anchor_clamps_to_a_char_boundary() {
    assert_eq!(clamp_to_boundary("aé", 2), 1);
    assert_eq!(clamp_to_boundary("ab", 9), 2);
}

/// A window with one field, bound to the default keys.
fn field<'a>(
    cx: &'a mut gpui::TestAppContext,
    text: &'static str,
) -> (Entity<TextArea>, &'a mut gpui::VisualTestContext) {
    cx.update(|cx| {
        crate::theme::set_theme(crate::theme::ThemeId::ALL[0], cx);
        bind_keys(cx);
        crate::components::modal::bind_keys(cx);
    });
    let (area, cx) = cx.add_window_view(|_, cx| {
        let mut area = TextArea::new(cx);
        area.load_document(text, cx);
        area
    });
    cx.update(|window, cx| window.focus(&area.focus_handle(cx), cx));
    cx.run_until_parked();
    (area, cx)
}

fn right_click(at: Point<Pixels>, cx: &mut gpui::VisualTestContext) {
    cx.simulate_mouse_down(at, MouseButton::Right, gpui::Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Right, gpui::Modifiers::default());
}

#[gpui::test]
fn right_click_keeps_a_selection_it_lands_in(cx: &mut gpui::TestAppContext) {
    let (area, cx) = field(cx, "hello world");
    area.update(cx, |a, cx| a.select_all_text(cx));
    cx.run_until_parked();
    right_click(point(px(2.), px(4.)), cx);
    area.read_with(cx, |a, _| {
        assert_eq!(a.selected_range(), 0..11);
        assert!(a.menu.is_some());
    });
    // Typing ends the menu.
    cx.simulate_input("x");
    area.read_with(cx, |a, _| {
        assert_eq!(a.text(), "x");
        assert!(a.menu.is_none());
    });
    right_click(point(px(300.), px(4.)), cx);
    area.read_with(cx, |a, _| assert_eq!(a.selected_range(), 1..1));
}

#[gpui::test]
fn enter_typed_by_an_on_screen_keyboard_submits_a_single_line(cx: &mut gpui::TestAppContext) {
    let (area, cx) = field(cx, "hello");
    area.update(cx, |a, _| a.single_line = true);
    let mut events = cx.events::<TextAreaEvent, _>(&area);
    area.update_in(cx, |a, window, cx| {
        a.replace_text_in_range(None, "\n", window, cx);
        assert_eq!(a.text(), "hello");
    });
    let submitted = std::iter::from_fn(|| events.try_recv().ok())
        .any(|event| matches!(event, TextAreaEvent::Submit));
    assert!(submitted);
}

#[gpui::test]
fn tapping_a_focused_field_asks_for_the_keyboard_again(cx: &mut gpui::TestAppContext) {
    let (area, cx) = field(cx, "hello");
    let asked = std::rc::Rc::new(std::cell::Cell::new(0));
    let count = asked.clone();
    crate::phone::set_keyboard_opener(move || count.set(count.get() + 1));
    let tap = |cx: &mut gpui::VisualTestContext| {
        cx.simulate_click(point(px(2.), px(4.)), gpui::Modifiers::default());
        cx.run_until_parked();
    };
    tap(cx);
    assert_eq!(asked.get(), 1);
    area.update(cx, |a, cx| a.set_disabled(true, cx));
    tap(cx);
    assert_eq!(asked.get(), 1);
}

#[gpui::test]
fn keyboard_menu_runs_a_command_and_gives_the_focus_back(cx: &mut gpui::TestAppContext) {
    let (area, cx) = field(cx, "hello");
    cx.simulate_keystrokes("shift-f10");
    area.update_in(cx, |a, window, cx| {
        assert!(a.menu.is_some());
        assert!(a.menu_focus.contains_focused(window, cx));
    });
    // Paste is first (nothing to undo, cut or copy), then Select all.
    cx.simulate_keystrokes("down enter");
    // A button acts when the key goes up again.
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("enter").unwrap(),
    });
    area.update_in(cx, |a, window, _| {
        assert_eq!(a.selected_range(), 0..5);
        assert!(a.menu.is_none());
        assert!(a.focus_handle.is_focused(window));
    });
    cx.simulate_keystrokes("shift-f10 escape");
    area.update_in(cx, |a, window, _| {
        assert!(a.menu.is_none());
        assert!(a.focus_handle.is_focused(window));
    });
}

#[gpui::test]
fn menu_commands_follow_the_field(cx: &mut gpui::TestAppContext) {
    let (area, cx) = field(cx, "secret");
    area.update(cx, |a, cx| {
        a.select_all_text(cx);
        let can = a.available();
        assert!(can.cut && can.copy && can.paste && !can.undo);
        a.set_masked(true, cx);
        let can = a.available();
        assert!(!can.cut && !can.copy && can.paste);
        a.set_masked(false, cx);
        a.insert_at_cursor("x", cx);
        assert!(a.available().undo);
        a.set_disabled(true, cx);
        a.select_all_text(cx);
        let can = a.available();
        assert!(can.copy && can.select_all);
        assert!(!can.undo && !can.cut && !can.paste);
    });
}

fn long_press(phase: gpui::TouchPhase, at: Point<Pixels>, cx: &mut gpui::VisualTestContext) {
    cx.simulate_event(gpui::LongPressEvent {
        phase,
        start_position: at,
        position: at,
    });
}

#[gpui::test]
fn long_press_selects_by_word_and_opens_the_menu(cx: &mut gpui::TestAppContext) {
    let (area, cx) = field(cx, "hello big world");
    let (first, last) = (point(px(2.), px(4.)), point(px(300.), px(4.)));
    long_press(gpui::TouchPhase::Started, first, cx);
    area.read_with(cx, |a, _| {
        assert_eq!(a.selected_range(), 0..5);
        assert!(a.menu.is_none());
    });
    long_press(gpui::TouchPhase::Moved, last, cx);
    area.read_with(cx, |a, _| assert_eq!(a.selected_range(), 0..15));
    long_press(gpui::TouchPhase::Moved, first, cx);
    long_press(gpui::TouchPhase::Ended, first, cx);
    area.read_with(cx, |a, _| {
        assert_eq!(a.selected_range(), 0..5);
        assert!(a.menu.is_some());
    });
}

#[gpui::test]
fn more_clicks_select_a_word_a_sentence_then_the_paragraph(cx: &mut gpui::TestAppContext) {
    let (area, cx) = field(cx, "One two. Three four.\nFive");
    let at = point(px(2.), px(4.));
    let press = |clicks: usize, cx: &mut gpui::VisualTestContext| {
        cx.simulate_event(MouseDownEvent {
            position: at,
            button: MouseButton::Left,
            click_count: clicks,
            ..Default::default()
        });
        area.read_with(cx, |a, _| a.selected_range())
    };
    assert_eq!(press(2, cx), 0..3);
    assert_eq!(press(3, cx), 0..8);
    assert_eq!(press(4, cx), 0..20);
    // Dragging on extends by whole paragraphs, to the second line here.
    let below = point(px(2.), px(30.));
    cx.simulate_mouse_move(below, MouseButton::Left, gpui::Modifiers::default());
    area.read_with(cx, |a, _| assert_eq!(a.selected_range(), 0..25));
    cx.simulate_mouse_up(below, MouseButton::Left, gpui::Modifiers::default());
    cx.simulate_mouse_move(at, None, gpui::Modifiers::default());
    area.read_with(cx, |a, _| assert_eq!(a.selected_range(), 0..25));
}

#[gpui::test]
fn macos_line_keys_move_select_and_delete(cx: &mut gpui::TestAppContext) {
    Platform::Mac.simulate(|| {
        let (area, cx) = field(cx, "one two\nthree");
        let state = |cx: &mut gpui::VisualTestContext| {
            area.read_with(cx, |a, _| (a.text().to_string(), a.selected_range()))
        };
        cx.simulate_keystrokes("cmd-up ctrl-e");
        assert_eq!(state(cx).1, 7..7);
        cx.simulate_keystrokes("cmd-shift-left");
        assert_eq!(state(cx).1, 0..7);
        cx.simulate_keystrokes("cmd-shift-down");
        // The other end of the selection stays.
        assert_eq!(state(cx).1, 7..13);
        cx.simulate_keystrokes("cmd-down cmd-backspace");
        assert_eq!(state(cx).0, "one two\n");
        // At the start of a line, the break before it goes.
        cx.simulate_keystrokes("cmd-backspace");
        assert_eq!(state(cx).0, "one two");
        cx.simulate_keystrokes("ctrl-a ctrl-f ctrl-k");
        assert_eq!(state(cx).0, "o");
    });
}
