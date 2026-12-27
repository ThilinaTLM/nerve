//! The browser entry point: the page (`index.html`) loads the module and calls
//! [`start`].
#![cfg(target_family = "wasm")]

use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn start(origin: String, webgpu: bool, from_daemon: bool, link: Option<String>) {
    nerve_app::web::run(origin, webgpu, from_daemon, link);
}

/// Opens a conversation in the running client.
#[wasm_bindgen]
pub fn open_conversation(conversation_id: String) {
    nerve_app::web::open_linked(conversation_id);
}
