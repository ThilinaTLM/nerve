//! Focus helpers shared by input-like components.

use gpui::{App, FocusHandle, MouseDownEvent, Window};

/// A left-mouse-down handler that focuses `handle`. Use it on a field's
/// whole box so a click on its padding (or the empty lines under the text)
/// focuses the input, and no focusable ancestor (a transcript, a list)
/// takes focus afterwards.
///
/// ```ignore
/// div().on_mouse_down(MouseButton::Left, focus_on_mouse_down(handle))
/// ```
pub fn focus_on_mouse_down(
    handle: FocusHandle,
) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    move |_, window, cx| {
        if !handle.is_focused(window) {
            window.focus(&handle, cx);
        }
        window.prevent_default();
    }
}
