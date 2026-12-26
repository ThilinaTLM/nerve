use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, ElementId, FocusHandle, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, SharedString, Styled, Task, Window, div, prelude::FluentBuilder, rems,
};

use super::{ButtonStyle, IconButton};
use crate::icon::IconName;
use crate::style::h_flex;
use crate::theme::Tone;

/// How long the first click waits for the second.
const ARMED_FOR: Duration = Duration::from_secs(3);

type Confirm = Rc<dyn Fn(&mut Window, &mut App)>;

struct State {
    /// Runs while the button waits for the second click.
    armed: Option<Task<()>>,
    focus: FocusHandle,
}

/// An icon button that acts on its second click: the first turns it into a
/// red check mark, and it turns back after three seconds. For actions that
/// cannot be undone but do not deserve a dialog.
#[derive(IntoElement)]
pub struct ConfirmButton {
    id: SharedString,
    icon: IconName,
    name: SharedString,
    in_place_of: Option<(SharedString, AnyElement)>,
    on_confirm: Confirm,
}

impl ConfirmButton {
    pub fn new(
        id: impl Into<SharedString>,
        icon: IconName,
        name: impl Into<SharedString>,
        on_confirm: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            icon,
            name: name.into(),
            in_place_of: None,
            on_confirm: Rc::new(on_confirm),
        }
    }

    /// Shows `element` (a row's time) and puts the button in its place while
    /// `group` is hovered, the button has focus or waits for the second click.
    /// With touch sizes both show, side by side.
    pub fn in_place_of(
        mut self,
        group: impl Into<SharedString>,
        element: impl IntoElement,
    ) -> Self {
        self.in_place_of = Some((group.into(), element.into_any_element()));
        self
    }
}

impl RenderOnce for ConfirmButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = ElementId::from(SharedString::from(format!("{}-armed", self.id)));
        let state = window.use_keyed_state(key, cx, |_, cx| State {
            armed: None,
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
        });
        let focus = state.read(cx).focus.clone();
        let armed = state.read(cx).armed.is_some();
        let shown = armed || focus.is_focused(window);
        let button = if armed {
            IconButton::new(
                self.id,
                IconName::Check,
                format!("{}: click again to confirm", self.name),
            )
            .style(ButtonStyle::Tinted(Tone::Destructive))
        } else {
            let button = IconButton::new(self.id, self.icon, self.name);
            match &self.in_place_of {
                Some((group, _)) => button.visible_on_hover(group.clone()),
                None => button,
            }
        };
        let on_confirm = self.on_confirm;
        let button = button.track_focus(&focus).on_click(move |_, window, cx| {
            cx.stop_propagation();
            if armed {
                state.update(cx, |state, cx| {
                    state.armed = None;
                    cx.notify();
                });
                return on_confirm(window, cx);
            }
            state.update(cx, |state, cx| {
                state.armed = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(ARMED_FOR).await;
                    let _ = this.update(cx, |state: &mut State, cx| {
                        state.armed = None;
                        cx.notify();
                    });
                }));
                cx.notify();
            });
        });
        let Some((group, element)) = self.in_place_of else {
            return button.into_any_element();
        };
        let row = h_flex().relative().flex_none().justify_end().gap_1();
        if crate::phone::touch_sizes() {
            return row.child(element).child(button).into_any_element();
        }
        row.child(
            div()
                .group_hover(group, |st| st.opacity(0.))
                .when(shown, |el| el.opacity(0.))
                .child(element),
        )
        .child(div().absolute().right(rems(-0.25)).child(button))
        .into_any_element()
    }
}

#[cfg(test)]
#[path = "tests/confirm_button.rs"]
mod tests;
