//! The browser's socket, opened to the page's own origin. The browser sends
//! the session cookie with the upgrade.

use std::time::Duration;

use futures::StreamExt as _;
use futures::channel::{mpsc, oneshot};
use wasm_bindgen::prelude::*;
use web_sys::{CloseEvent, MessageEvent, WebSocket};

use super::ConnectError;
use crate::web::{js_message, window};
use crate::{DaemonTarget, HttpError, LifecycleState};

enum Event {
    Open,
    Text(String),
    Closed(String),
}

/// Closes the socket when dropped, so an abandoned handshake leaves none open.
struct Socket {
    socket: WebSocket,
    _on_open: Closure<dyn FnMut()>,
    _on_message: Closure<dyn FnMut(MessageEvent)>,
    _on_close: Closure<dyn FnMut(CloseEvent)>,
}

impl Drop for Socket {
    fn drop(&mut self) {
        // The closures die with this struct; the browser must not call them.
        self.socket.set_onopen(None);
        self.socket.set_onmessage(None);
        self.socket.set_onclose(None);
        let _ = self.socket.close();
    }
}

pub(super) struct Sender(Socket);
pub(super) struct Receiver(mpsc::UnboundedReceiver<Event>);

pub(super) fn spawn<F: Future<Output = ()> + 'static>(
    _name: String,
    actor: impl FnOnce() -> F + Send + 'static,
) {
    wasm_bindgen_futures::spawn_local(actor());
}

/// Clears the timeout when dropped, before its callback goes away.
struct Timer {
    window: web_sys::Window,
    id: Option<i32>,
    _wake: Closure<dyn FnMut()>,
}

impl Drop for Timer {
    fn drop(&mut self) {
        if let Some(id) = self.id {
            self.window.clear_timeout_with_handle(id);
        }
    }
}

pub(super) async fn sleep(duration: Duration) {
    let Ok(window) = window() else { return };
    let (done, wait) = oneshot::channel::<()>();
    let wake = Closure::once(move || {
        let _ = done.send(());
    });
    let id = window
        .set_timeout_with_callback_and_timeout_and_arguments_0(
            wake.as_ref().unchecked_ref(),
            duration.as_millis().min(i32::MAX as u128) as i32,
        )
        .ok();
    let _timer = Timer {
        window,
        id,
        _wake: wake,
    };
    let _ = wait.await;
}

pub(super) async fn connect(
    target: &DaemonTarget,
    path: &str,
) -> Result<(Sender, Receiver), ConnectError> {
    let (sender, mut receiver) = open(target, path).map_err(ConnectError::Failed)?;
    match receiver.0.next().await {
        Some(Event::Open) => Ok((sender, receiver)),
        _ => Err(why_refused(target).await),
    }
}

fn open(target: &DaemonTarget, path: &str) -> Result<(Sender, Receiver), String> {
    let origin = crate::daemon_origin(target).map_err(|e| format!("{e:#}"))?;
    // `http` becomes `ws` and `https` becomes `wss`.
    let url = format!("{}{path}", origin.replacen("http", "ws", 1));
    let socket = WebSocket::new(&url).map_err(|e| js_message(&e))?;
    let (events, receiver) = mpsc::unbounded();
    let on_open = Closure::<dyn FnMut()>::new({
        let events = events.clone();
        move || {
            let _ = events.unbounded_send(Event::Open);
        }
    });
    let on_message = Closure::<dyn FnMut(MessageEvent)>::new({
        let events = events.clone();
        move |message: MessageEvent| {
            if let Some(text) = message.data().as_string() {
                let _ = events.unbounded_send(Event::Text(text));
            }
        }
    });
    let on_close = Closure::<dyn FnMut(CloseEvent)>::new(move |close: CloseEvent| {
        let reason = format!(
            "daemon closed the connection: {} {}",
            close.code(),
            close.reason()
        );
        let _ = events.unbounded_send(Event::Closed(reason.trim_end().to_string()));
    });
    socket.set_onopen(Some(on_open.as_ref().unchecked_ref()));
    socket.set_onmessage(Some(on_message.as_ref().unchecked_ref()));
    socket.set_onclose(Some(on_close.as_ref().unchecked_ref()));
    let socket = Socket {
        socket,
        _on_open: on_open,
        _on_message: on_message,
        _on_close: on_close,
    };
    Ok((Sender(socket), Receiver(receiver)))
}

/// A browser does not say why a WebSocket failed, so ask over HTTP.
async fn why_refused(target: &DaemonTarget) -> ConnectError {
    match crate::get_lifecycle(target).await {
        Ok(lifecycle) if lifecycle.state == LifecycleState::Ready => {
            let session = crate::access_request(target, "GET", "/session", &().into()).await;
            if session.is_ok_and(|session| session["authenticated"] == false) {
                return signed_out();
            }
            ConnectError::Failed("the daemon refused the connection".into())
        }
        Ok(lifecycle) => ConnectError::Unreachable(lifecycle.message),
        Err(e) => match e.downcast_ref::<HttpError>() {
            Some(http) if http.status == 401 => signed_out(),
            Some(http) if http.status == 503 => ConnectError::Unreachable(http.message.clone()),
            // Not `Unreachable`: this daemon may be across a network, where
            // retrying four times a second is too much.
            _ => ConnectError::Failed("the daemon can't be reached".into()),
        },
    }
}

/// Reloads the page, which then asks the user to sign in. Retrying with a
/// credential the daemon refuses would get this address locked out.
fn signed_out() -> ConnectError {
    if let Ok(window) = window() {
        let _ = window.location().reload();
    }
    ConnectError::Failed("signed out".into())
}

impl Sender {
    pub(super) async fn send(&mut self, text: String) -> Result<(), String> {
        // The browser drops frames sent to a closed socket without an error.
        if self.0.socket.ready_state() != WebSocket::OPEN {
            return Err("connection ended".into());
        }
        self.0
            .socket
            .send_with_str(&text)
            .map_err(|e| js_message(&e))
    }

    pub(super) async fn close(&mut self) {
        let _ = self.0.socket.close();
    }
}

impl Receiver {
    /// The next text frame, or why there are no more. Cancel-safe.
    pub(super) async fn next(&mut self) -> Result<String, String> {
        loop {
            match self.0.next().await {
                Some(Event::Text(text)) => return Ok(text),
                Some(Event::Open) => {}
                Some(Event::Closed(reason)) => return Err(reason),
                None => return Err("connection ended".into()),
            }
        }
    }
}
