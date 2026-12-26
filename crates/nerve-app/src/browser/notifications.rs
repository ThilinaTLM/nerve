//! The browser's notifications, in place of the desktop's notifier
//! (`attention/system.rs`): one per tag, a click focuses the page.

use std::collections::HashMap;

use futures::channel::mpsc;
use gpui::App;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast as _, JsValue};
use web_sys::{Notification as Shown, NotificationOptions, NotificationPermission};

use crate::attention::system::{Notification, Response};

type OnClick = Closure<dyn FnMut()>;

pub struct Notifier {
    responses: mpsc::UnboundedSender<Response>,
    /// With each one's click listener, which lives as long as it does.
    shown: HashMap<String, (Shown, OnClick)>,
}

/// Asks for the permission, if the user has not answered yet. Call it from a
/// tap; the future resolves once they have.
pub fn request_permission() -> impl Future<Output = ()> {
    let asked = (supported() && Shown::permission() == NotificationPermission::Default)
        .then(|| Shown::request_permission().ok())
        .flatten();
    async move {
        if let Some(asked) = asked {
            let _ = wasm_bindgen_futures::JsFuture::from(asked).await;
        }
    }
}

fn supported() -> bool {
    web_sys::window().is_some_and(|window| {
        js_sys::Reflect::has(&window, &JsValue::from_str("Notification")).unwrap_or(false)
    })
}

impl Notifier {
    pub fn new(responses: mpsc::UnboundedSender<Response>, _: &mut App) -> Self {
        Self {
            responses,
            shown: HashMap::new(),
        }
    }

    pub fn show(&mut self, notification: Notification, _: &mut App) {
        let tag = notification.tag;
        let shown = (supported() && Shown::permission() == NotificationPermission::Granted)
            .then(|| {
                let options = NotificationOptions::new();
                options.set_body(&notification.body);
                options.set_tag(&tag);
                options.set_silent(Some(true));
                Shown::new_with_options(&notification.title, &options).ok()
            })
            .flatten();
        let Some(shown) = shown else {
            // Refused, or a phone browser, which only shows pushed ones.
            let _ = self.responses.unbounded_send(Response::Failed(tag));
            return;
        };
        let (responses, clicked) = (self.responses.clone(), tag.clone());
        let on_click = Closure::<dyn FnMut()>::new(move || {
            if let Some(window) = web_sys::window() {
                let _ = window.focus();
            }
            let _ = responses.unbounded_send(Response::Clicked(clicked.clone()));
        });
        shown.set_onclick(Some(on_click.as_ref().unchecked_ref()));
        self.shown.insert(tag, (shown, on_click));
    }

    pub fn withdraw(&mut self, tag: &str, _: &mut App) {
        if let Some((shown, _)) = self.shown.remove(tag) {
            shown.close();
        }
    }

    /// A page has no icon to count on.
    pub fn count(&mut self, _: u32, _: &mut App) {}

    pub fn close(&mut self) {}
}
